//! The Humble Bundle services (Phase 94, SVC-04): the session, library sync and key redeem, ported
//! from the TypeScript sidecar. Each plan adds its modules and ops here.
//!
//! Tauri-free, no environment reads, no `keyring`, and a child process only ever through the
//! `SpecRunner` the shell injects (never a spawn of this crate's own). Everything an op needs
//! arrives in [`ctx::HumbleCtx`]. Every op goes through [`dispatch`], which answers
//! `unknown op: <op>` for a name not in [`OPS`].
//!
//! This crate depends on neither `gamelib-shortcuts` nor `tauri`; `cargo tree` proves it (94-02).

pub mod action;
pub mod adapter;
pub mod app_id_resolver;
pub mod classify;
pub mod ctx;
pub mod dedup;
pub mod expiration_alerts;
pub mod http;
pub mod js_date;
pub mod js_value;
pub mod library;
pub mod secrets;
pub mod stores;
pub mod sync_fence;
pub mod title_match;
pub mod user;
pub mod user_agent;

use ctx::HumbleCtx;
use serde_json::Value;
use std::future::Future;
use std::panic::{catch_unwind, AssertUnwindSafe};
use std::pin::Pin;
use std::sync::OnceLock;
use std::task::{Context, Poll};
use tokio::runtime::{Builder, Handle, Runtime};

/// Ops reachable from the shell. Keep sorted; each plan adds its own.
pub const OPS: &[&str] = &[
    "humble_check_health",
    "humble_clear_ownership_override",
    "humble_disconnect",
    "humble_get_claim_annotations",
    "humble_get_gifted_at",
    "humble_get_keys",
    "humble_get_ownership_overrides",
    "humble_get_revealed_key_value",
    "humble_get_sync_state",
    "humble_get_user_info",
    "humble_is_logged_in",
    "humble_login_navigated",
    "humble_mark_redeemed",
    "humble_recompute_ownership",
    "humble_reconnect",
    "humble_record_gift_link_opened",
    "humble_reveal_key",
    "humble_set_ownership_override",
    "humble_sign_in_probe",
    "humble_start_login",
    "humble_stop_login",
    "humble_sync",
    "humble_undo_redeemed",
];

/// Ops that exist only in this crate's own unit tests, to pin the dispatch contract. Never part of
/// a release [`OPS`].
#[cfg(test)]
const TEST_OPS: &[&str] = &["humble_test_echo", "humble_test_panic"];

fn test_ops() -> &'static [&'static str] {
    #[cfg(test)]
    {
        TEST_OPS
    }
    #[cfg(not(test))]
    {
        &[]
    }
}

/// Runs `op` over `args`. `Err` is only an unknown op, bad arguments, a missing collaborator, a
/// shutdown, a wrong thread or a panic (`<op>:panic`).
pub async fn dispatch(op: &str, args: &[Value], ctx: &HumbleCtx) -> Result<Value, String> {
    let Some(name) = OPS
        .iter()
        .copied()
        .chain(test_ops().iter().copied())
        .find(|o| *o == op)
    else {
        return Err(format!("unknown op: {op}"));
    };
    guarded(name, ctx, route(name, args, ctx)).await
}

/// Each plan adds its arms here, in step with `OPS`.
async fn route(op: &str, args: &[Value], ctx: &HumbleCtx) -> Result<Value, String> {
    #[cfg(test)]
    if let Some(done) = test_route(op, args) {
        return done;
    }
    match op {
        "humble_get_gifted_at" => {
            no_args(op, args)?;
            Ok(map_value(stores::gifted_at(ctx)))
        }
        "humble_get_ownership_overrides" => {
            no_args(op, args)?;
            Ok(map_value(stores::ownership_overrides(ctx)))
        }
        "humble_get_keys" => {
            no_args(op, args)?;
            Ok(library::keys::get_keys(ctx))
        }
        "humble_get_sync_state" => {
            no_args(op, args)?;
            Ok(library::keys::get_sync_state(ctx))
        }
        "humble_recompute_ownership" => {
            no_args(op, args)?;
            library::ownership::recompute_ownership(ctx)
                .map(|()| Value::Null)
                .map_err(|e| write_failed(op, &e))
        }
        "humble_get_claim_annotations" => {
            no_args(op, args)?;
            Ok(library::annotations::get_claim_annotations(ctx))
        }
        "humble_mark_redeemed" => {
            let key: KeyArgs = decode(op, args)?;
            library::redeemed::mark_redeemed(ctx, &key.gamekey, &key.machine_name)
                .map(library::redeemed::RedeemOutcome::to_value)
                .map_err(|e| write_failed(op, &e))
        }
        "humble_undo_redeemed" => {
            let key: KeyArgs = decode(op, args)?;
            library::redeemed::undo_redeemed(ctx, &key.gamekey, &key.machine_name)
                .map(|()| Value::Null)
                .map_err(|e| write_failed(op, &e))
        }
        "humble_set_ownership_override" => {
            let key: MachineArgs = decode(op, args)?;
            library::overrides::set_ownership_override(ctx, &key.machine_name)
                .map(|_| Value::Null)
                .map_err(|e| write_failed(op, &e))
        }
        "humble_clear_ownership_override" => {
            let key: MachineArgs = decode(op, args)?;
            library::overrides::clear_ownership_override(ctx, &key.machine_name)
                .map(|()| Value::Null)
                .map_err(|e| write_failed(op, &e))
        }
        "humble_record_gift_link_opened" => {
            let key: MachineArgs = decode(op, args)?;
            library::gift::record_gift_link_opened(ctx, &key.machine_name)
                .map(|_| Value::Null)
                .map_err(|e| write_failed(op, &e))
        }
        "humble_reveal_key" => {
            let key: KeyArgs = decode(op, args)?;
            Ok(
                library::reveal::reveal_key(ctx, &key.gamekey, &key.machine_name)
                    .await
                    .to_value(),
            )
        }
        "humble_get_revealed_key_value" => {
            // C4: the one op that returns a stored key value, and only on this explicit read.
            let key: KeyArgs = decode(op, args)?;
            Ok(
                library::reveal::get_revealed_key_value(ctx, &key.gamekey, &key.machine_name)
                    .map_or(Value::Null, Value::String),
            )
        }
        "humble_start_login" => {
            no_args(op, args)?;
            Ok(user::login::start_login(ctx).await.to_value())
        }
        "humble_reconnect" => {
            no_args(op, args)?;
            Ok(user::login::reconnect(ctx).await.to_value())
        }
        "humble_stop_login" => {
            no_args(op, args)?;
            user::login::stop_login(ctx);
            Ok(Value::Null)
        }
        "humble_login_navigated" => {
            no_args(op, args)?;
            user::login::notify_login_navigated(ctx);
            Ok(Value::Null)
        }
        "humble_disconnect" => {
            no_args(op, args)?;
            user::disconnect::disconnect(ctx).await;
            Ok(Value::Null)
        }
        "humble_is_logged_in" => {
            no_args(op, args)?;
            Ok(Value::Bool(user::probe::is_logged_in(ctx)))
        }
        "humble_get_user_info" => {
            no_args(op, args)?;
            Ok(user::probe::get_user_details(ctx))
        }
        "humble_check_health" => {
            no_args(op, args)?;
            Ok(Value::String(
                user::probe::check_health_and_flag_expiry(ctx)
                    .await
                    .word()
                    .to_string(),
            ))
        }
        "humble_sign_in_probe" => {
            let trigger: TriggerArgs = decode(op, args)?;
            let trigger = user::probe::ProbeTrigger::parse(&trigger.trigger)
                .ok_or_else(|| format!("{op}:bad-args"))?;
            Ok(user::sign_in::sign_in_probe(ctx, trigger).await.to_value())
        }
        "humble_sync" => {
            no_args(op, args)?;
            let outcome = library::sync::sync(ctx).await;
            if let Some(pass) = outcome.app_id_pass {
                spawn_app_id_pass(ctx, pass);
            }
            Ok(serde_json::json!({ "status": outcome.status.word() }))
        }
        _ => Err(format!("unknown op: {op}")),
    }
}

/// Runs the Steam app-id pass a sync started, in the background on the crate's own runtime: the sync's
/// reply does not wait for it (it must not hold the renderer's sync spinner). The pass holds its own
/// shutdown registrant from the moment the sync started it.
pub fn spawn_app_id_pass(ctx: &HumbleCtx, pass: library::sync::AppIdPass) {
    let ctx = ctx.clone();
    match runtime() {
        Ok(runtime) => {
            runtime.spawn(async move { library::sync::run_app_id_pass(&ctx, pass).await });
        }
        // No runtime to run on: the pass is dropped, which frees its slot and its registrant.
        Err(_) => drop(pass),
    }
}

/// An op that takes no argument: exactly `[]`. The error is the fixed `<op>:bad-args`.
fn no_args(op: &str, args: &[Value]) -> Result<(), String> {
    if args.is_empty() {
        Ok(())
    } else {
        Err(format!("{op}:bad-args"))
    }
}

/// A string-keyed map as the JSON object the renderer reads.
fn map_value(map: std::collections::BTreeMap<String, Value>) -> Value {
    Value::Object(map.into_iter().collect())
}

/// A store write that did not happen, as the fixed word an op answers with (never a path or a value).
fn write_failed(op: &str, error: &stores::WriteError) -> String {
    format!(
        "{op}:{}",
        match error {
            stores::WriteError::Unavailable(_) => "store-unavailable",
            stores::WriteError::Unreadable(_) => "store-unreadable",
            stores::WriteError::Io(_) => "store-write-failed",
        }
    )
}

/// The key identity the claim ops take: `{ gamekey, machineName }`. The reveal op takes the same shape.
#[derive(Debug, PartialEq, Eq, serde::Deserialize)]
#[serde(deny_unknown_fields, rename_all = "camelCase")]
pub struct KeyArgs {
    pub gamekey: String,
    pub machine_name: String,
}

/// The trigger the sign-in probe op takes: `{ trigger }`, one of the two labels
/// ([`user::probe::ProbeTrigger`]). The sidecar's pass sends `boot-probe`.
#[derive(serde::Deserialize)]
#[serde(deny_unknown_fields)]
struct TriggerArgs {
    trigger: String,
}

/// The machine name the override and gift-link ops take: `{ machineName }`. (The TypeScript handlers took
/// the bare string; the one-commit switch wraps it.)
#[derive(Debug, PartialEq, Eq, serde::Deserialize)]
#[serde(deny_unknown_fields, rename_all = "camelCase")]
pub struct MachineArgs {
    pub machine_name: String,
}

/// The one object argument of an op, decoded strictly (the arg structs deny unknown fields). The
/// error is a fixed `<op>:bad-args`: a renderer or sidecar string never reaches it.
fn decode<T: serde::de::DeserializeOwned>(op: &str, args: &[Value]) -> Result<T, String> {
    let [arg] = args else {
        return Err(format!("{op}:bad-args"));
    };
    serde_json::from_value(arg.clone()).map_err(|_| format!("{op}:bad-args"))
}

/// The longest id the renderer's schemas accept (`nonEmptyString(256)` in `humble.ts` and `humbleLogin.ts`),
/// counted in UTF-16 units as zod counts a string.
pub const ID_MAX_UNITS: usize = 256;

/// Why a renderer argument was refused: the JSON path and the zod-vocabulary code, fixed literals only.
/// The renderer's value is never part of it (T-94-55).
pub type ArgRejection = (&'static str, &'static str);

/// The argument tuple a renderer channel carries (D-16: the Rust decode is the schema).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum RendererArgs {
    /// `z.tuple([])`.
    None,
    /// `z.tuple([machineName])`: one bare string, 1 to [`ID_MAX_UNITS`] units. The op takes
    /// [`MachineArgs`], so the decode wraps it.
    MachineName,
    /// `z.tuple([z.strictObject({ gamekey, machineName })])`, both 1 to [`ID_MAX_UNITS`] units. The op
    /// takes [`KeyArgs`], the same object.
    KeyIdentity,
}

/// One Humble channel the renderer reaches: its name, the op that answers it, the tuple it carries and
/// whether it is a fire-and-forget send.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct RendererChannel {
    pub channel: &'static str,
    pub op: &'static str,
    pub args: RendererArgs,
    pub send: bool,
}

const fn channel(
    channel: &'static str,
    op: &'static str,
    args: RendererArgs,
    send: bool,
) -> RendererChannel {
    RendererChannel {
        channel,
        op,
        args,
        send,
    }
}

/// Every Humble renderer channel the shell serves natively since the switch (94-29, the `humble` slice of
/// `nativeChannels.json`), with the op behind it. `humbleGetGiftedAt` and `humbleGetOwnershipOverrides` are not here: they are
/// native already (94-13). The dev-only `humbleRunValidation` has no Rust op and no channel (D-28).
pub const RENDERER_CHANNELS: &[RendererChannel] = &[
    channel(
        "humbleCheckHealth",
        "humble_check_health",
        RendererArgs::None,
        false,
    ),
    channel(
        "humbleClearOwnershipOverride",
        "humble_clear_ownership_override",
        RendererArgs::MachineName,
        false,
    ),
    channel(
        "humbleDisconnect",
        "humble_disconnect",
        RendererArgs::None,
        true,
    ),
    channel(
        "humbleGetClaimAnnotations",
        "humble_get_claim_annotations",
        RendererArgs::None,
        false,
    ),
    channel(
        "humbleGetKeys",
        "humble_get_keys",
        RendererArgs::None,
        false,
    ),
    channel(
        "humbleGetRevealedKeyValue",
        "humble_get_revealed_key_value",
        RendererArgs::KeyIdentity,
        false,
    ),
    channel(
        "humbleGetSyncState",
        "humble_get_sync_state",
        RendererArgs::None,
        false,
    ),
    channel(
        "humbleGetUserInfo",
        "humble_get_user_info",
        RendererArgs::None,
        false,
    ),
    channel(
        "humbleMarkRedeemed",
        "humble_mark_redeemed",
        RendererArgs::KeyIdentity,
        false,
    ),
    channel(
        "humbleReconnect",
        "humble_reconnect",
        RendererArgs::None,
        false,
    ),
    channel(
        "humbleRecordGiftLinkOpened",
        "humble_record_gift_link_opened",
        RendererArgs::MachineName,
        false,
    ),
    channel(
        "humbleRevealKey",
        "humble_reveal_key",
        RendererArgs::KeyIdentity,
        false,
    ),
    channel(
        "humbleSetOwnershipOverride",
        "humble_set_ownership_override",
        RendererArgs::MachineName,
        false,
    ),
    channel(
        "humbleStartLogin",
        "humble_start_login",
        RendererArgs::None,
        false,
    ),
    channel(
        "humbleStopLogin",
        "humble_stop_login",
        RendererArgs::None,
        true,
    ),
    channel("humbleSync", "humble_sync", RendererArgs::None, false),
    channel(
        "humbleUndoRedeemed",
        "humble_undo_redeemed",
        RendererArgs::KeyIdentity,
        false,
    ),
];

/// The channel named `name`, or `None` for any other text.
pub fn renderer_channel(name: &str) -> Option<&'static RendererChannel> {
    RENDERER_CHANNELS.iter().find(|c| c.channel == name)
}

/// One id string as the schema reads it: a string of 1 to [`ID_MAX_UNITS`] UTF-16 units.
fn id_string<'a>(value: Option<&'a Value>, path: &'static str) -> Result<&'a str, ArgRejection> {
    let Some(Value::String(text)) = value else {
        return Err((path, "invalid_type"));
    };
    match text.encode_utf16().count() {
        0 => Err((path, "too_small")),
        n if n > ID_MAX_UNITS => Err((path, "too_big")),
        _ => Ok(text),
    }
}

impl RendererArgs {
    /// Decodes the renderer's argument list the way the zod tuple does and returns the argument list
    /// the op takes. A bare machine name is wrapped as `{ machineName }`; a key identity is rebuilt from
    /// its two decoded strings. The rejection is a fixed path and code, never the value.
    pub fn decode(self, args: &[Value]) -> Result<Vec<Value>, ArgRejection> {
        match (self, args) {
            (RendererArgs::None, []) => Ok(Vec::new()),
            (RendererArgs::None, _) => Err(("(args)", "too_big")),
            (_, []) => Err(("(args)", "too_small")),
            (_, [_, _, ..]) => Err(("(args)", "too_big")),
            (RendererArgs::MachineName, [one]) => {
                let machine_name = id_string(Some(one), "0")?;
                Ok(vec![serde_json::json!({ "machineName": machine_name })])
            }
            (RendererArgs::KeyIdentity, [Value::Object(map)]) => {
                if map.keys().any(|k| k != "gamekey" && k != "machineName") {
                    return Err(("0", "unrecognized_keys"));
                }
                let gamekey = id_string(map.get("gamekey"), "0.gamekey")?;
                let machine_name = id_string(map.get("machineName"), "0.machineName")?;
                Ok(vec![
                    serde_json::json!({ "gamekey": gamekey, "machineName": machine_name }),
                ])
            }
            (RendererArgs::KeyIdentity, [_]) => Err(("0", "invalid_type")),
        }
    }
}

/// The op wrapper (D-20): `work` runs holding a `Shutdown` registrant for exactly its lifetime and
/// is raced against the shutdown token, answering `<op>:shutdown` when cancelled and `<op>:panic`
/// when it panics. Once shutdown has begun, `work` is not started at all.
pub async fn guarded<F>(op: &str, ctx: &HumbleCtx, work: F) -> Result<Value, String>
where
    F: Future<Output = Result<Value, String>>,
{
    let _registrant = ctx.shutdown.register("humble");
    let token = ctx.shutdown.token();
    let work = std::pin::pin!(work);
    let mut work = CatchUnwind(work);
    tokio::select! {
        biased;
        _ = token.cancelled() => {
            // Fixed text: the op name and a category, never an argument (T-94-24).
            ctx.warn(&format!("{op}: stopped by shutdown"));
            Err(format!("{op}:shutdown"))
        }
        done = &mut work => match done {
            Ok(result) => result,
            Err(()) => {
                ctx.warn(&format!("{op}: panicked"));
                Err(format!("{op}:panic"))
            }
        },
    }
}

/// `futures::FutureExt::catch_unwind` for one future, without the crate: a panic in `poll` is an
/// `Err(())` and the future is never polled again.
struct CatchUnwind<'a, F>(Pin<&'a mut F>);

impl<F: Future> Future for CatchUnwind<'_, F> {
    type Output = Result<F::Output, ()>;

    fn poll(self: Pin<&mut Self>, cx: &mut Context<'_>) -> Poll<Self::Output> {
        let this = self.get_mut();
        match catch_unwind(AssertUnwindSafe(|| this.0.as_mut().poll(cx))) {
            Ok(Poll::Ready(value)) => Poll::Ready(Ok(value)),
            Ok(Poll::Pending) => Poll::Pending,
            Err(_) => Poll::Ready(Err(())),
        }
    }
}

/// The crate-owned runtime the synchronous entry point blocks on. Two workers, like
/// `gamelib-steamcm`'s: the shell's `rustInvoke` workers may call in concurrently.
fn runtime() -> Result<&'static Runtime, String> {
    static RUNTIME: OnceLock<Result<Runtime, String>> = OnceLock::new();
    RUNTIME
        .get_or_init(|| {
            Builder::new_multi_thread()
                .worker_threads(2)
                .thread_name("humble")
                .enable_all()
                .build()
                .map_err(|e| e.to_string())
        })
        .as_ref()
        .map_err(Clone::clone)
}

/// How long the boot migration may run before the shell stops waiting for it (D-18): a cold Keychain can
/// hold a read for the shell's own 45 s bound, and boot must not wait on that.
pub const HUMBLE_MIGRATION_BOUND: std::time::Duration = std::time::Duration::from_secs(10);

/// Runs [`secrets::migrate_plaintext`] once, in the background, as bounded boot work (D-18, D-21), and
/// hands `report` exactly one word describing how it ended: an outcome label (see
/// [`secrets::MigrationOutcome::label`]), `timeout` when it ran past `bound`, `shutdown` when the
/// application began to exit first (the work is then not started at all if it had not begun), or
/// `panic`. The word never carries a value, a length or a path.
///
/// The work holds a `Shutdown` registrant named `humble-migration` for as long as it really runs, so an
/// exit waits for it within the one exit budget instead of cutting a config write short. After `bound`
/// the wait is abandoned (a blocking Keychain call cannot be interrupted) but the registrant is still
/// held by the worker until it returns.
///
/// Callable from any thread: the work runs on the crate's own runtime. An error is only a runtime that
/// could not be built.
pub fn spawn_humble_migration(
    ctx: std::sync::Arc<HumbleCtx>,
    bound: std::time::Duration,
    report: impl FnOnce(&'static str) + Send + 'static,
) -> Result<(), String> {
    let runtime = runtime().map_err(|e| format!("humble_migrate:no-runtime ({e})"))?;
    runtime.spawn(async move {
        let token = ctx.shutdown.token();
        if token.is_cancelled() {
            report("shutdown");
            return;
        }
        let registrant = ctx.shutdown.register("humble-migration");
        let worker = std::sync::Arc::clone(&ctx);
        let work = tokio::task::spawn_blocking(move || {
            let _registrant = registrant;
            secrets::migrate_plaintext(&worker)
        });
        let word = tokio::select! {
            biased;
            _ = token.cancelled() => "shutdown",
            done = tokio::time::timeout(bound, work) => match done {
                Ok(Ok(outcome)) => outcome.label(),
                Ok(Err(_)) => "panic",
                Err(_) => "timeout",
            },
        };
        report(word);
    });
    Ok(())
}

/// [`dispatch`] for a plain thread: blocks on the crate's own runtime. Called from inside a tokio
/// runtime it answers `<op>:wrong-thread` instead of panicking in `block_on`.
pub fn dispatch_sync(op: &str, args: &[Value], ctx: &HumbleCtx) -> Result<Value, String> {
    if Handle::try_current().is_ok() {
        return Err(format!("{op}:wrong-thread"));
    }
    runtime()
        .map_err(|e| format!("{op}:no-runtime ({e})"))?
        .block_on(dispatch(op, args, ctx))
}

#[cfg(test)]
#[derive(serde::Deserialize)]
#[serde(deny_unknown_fields)]
struct EchoArgs {
    n: u64,
}

/// The test-only arms: `echo` proves the strict decode and a success, `panic` the `<op>:panic` arm.
#[cfg(test)]
fn test_route(op: &str, args: &[Value]) -> Option<Result<Value, String>> {
    match op {
        "humble_test_echo" => Some(decode::<EchoArgs>(op, args).map(|a| Value::from(a.n))),
        "humble_test_panic" => panic!("test panic"),
        _ => None,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use gamelib_core::clock::SystemClock;
    use gamelib_core::shutdown::Shutdown;
    use gamelib_store::host::StoreHost;
    use serde_json::json;
    use std::sync::Arc;
    use std::time::Duration;

    fn ctx(shutdown: Shutdown) -> HumbleCtx {
        HumbleCtx::new(
            Arc::new(StoreHost::new()),
            std::path::PathBuf::new(),
            Arc::new(SystemClock),
            ctx::Platform::Linux,
            shutdown,
            Arc::new(http::NoHttp),
        )
    }

    #[test]
    fn ops_are_sorted_and_unique() {
        assert!(OPS.windows(2).all(|w| w[0] < w[1]));
    }

    #[test]
    fn test_ops_never_reach_a_release_ops_list() {
        for op in TEST_OPS {
            assert!(!OPS.contains(op), "{op} must not be in OPS");
        }
    }

    #[tokio::test]
    async fn an_unknown_op_is_named() {
        let got = dispatch("humble_nope", &[], &ctx(Shutdown::new())).await;
        assert_eq!(got, Err("unknown op: humble_nope".to_string()));
    }

    #[tokio::test]
    async fn a_known_op_answers_its_value() {
        let got = dispatch(
            "humble_test_echo",
            &[json!({ "n": 7 })],
            &ctx(Shutdown::new()),
        )
        .await;
        assert_eq!(got, Ok(json!(7)));
    }

    #[tokio::test]
    async fn bad_args_never_echo_the_input() {
        let ctx = ctx(Shutdown::new());
        let op = "humble_test_echo";
        let want = Err(format!("{op}:bad-args"));
        assert_eq!(dispatch(op, &[], &ctx).await, want);
        assert_eq!(
            dispatch(op, &[json!({ "n": 1 }), json!({ "n": 2 })], &ctx).await,
            want
        );
        assert_eq!(
            dispatch(op, &[json!({ "n": "secret-text" })], &ctx).await,
            want
        );
        assert_eq!(
            dispatch(op, &[json!({ "n": 1, "extra": "secret-text" })], &ctx).await,
            want
        );
    }

    #[tokio::test]
    async fn the_user_ops_refuse_arguments_they_do_not_take_and_never_echo_them() {
        let ctx = ctx(Shutdown::new());
        for op in [
            "humble_start_login",
            "humble_reconnect",
            "humble_stop_login",
            "humble_login_navigated",
            "humble_disconnect",
            "humble_is_logged_in",
            "humble_get_user_info",
            "humble_check_health",
        ] {
            assert_eq!(
                dispatch(op, &[json!("secret-text")], &ctx).await,
                Err(format!("{op}:bad-args")),
                "{op}"
            );
        }
    }

    #[tokio::test]
    async fn the_sign_in_probe_takes_one_of_the_two_triggers() {
        let ctx = ctx(Shutdown::new());
        let op = "humble_sign_in_probe";
        let bad = Err(format!("{op}:bad-args"));
        assert_eq!(dispatch(op, &[], &ctx).await, bad);
        assert_eq!(
            dispatch(op, &[json!({ "trigger": "secret-text" })], &ctx).await,
            bad
        );
        assert_eq!(
            dispatch(op, &[json!({ "trigger": "boot-probe", "x": 1 })], &ctx).await,
            bad
        );
        // A fresh profile has no session: unknown, and the verdict applies nothing.
        assert_eq!(
            dispatch(op, &[json!({ "trigger": "boot-probe" })], &ctx).await,
            Ok(json!({ "outcome": "unknown", "applied": true }))
        );
    }

    #[tokio::test]
    async fn a_fresh_profile_is_signed_out_with_no_details() {
        let ctx = ctx(Shutdown::new());
        assert_eq!(
            dispatch("humble_is_logged_in", &[], &ctx).await,
            Ok(json!(false))
        );
        assert_eq!(
            dispatch("humble_get_user_info", &[], &ctx).await,
            Ok(Value::Null)
        );
    }

    #[tokio::test]
    async fn a_panicking_op_answers_panic() {
        let got = dispatch("humble_test_panic", &[], &ctx(Shutdown::new())).await;
        assert_eq!(got, Err("humble_test_panic:panic".to_string()));
    }

    #[tokio::test]
    async fn a_cancelled_token_answers_shutdown_and_starts_no_work() {
        let shutdown = Shutdown::new();
        // `drain` cancels the token; nothing is registered yet, so it returns at once.
        assert!(shutdown.drain(Duration::ZERO).is_empty());
        let got = dispatch("humble_test_echo", &[json!({ "n": 1 })], &ctx(shutdown)).await;
        assert_eq!(got, Err("humble_test_echo:shutdown".to_string()));
    }

    #[tokio::test]
    async fn the_registrant_is_released_when_the_op_ends() {
        let shutdown = Shutdown::new();
        let ctx = ctx(shutdown.clone());
        let done = dispatch("humble_test_echo", &[json!({ "n": 1 })], &ctx).await;
        assert_eq!(done, Ok(json!(1)));
        // Nothing still held: the drain finds no name to wait on.
        assert!(shutdown.drain(Duration::from_millis(50)).is_empty());
    }

    /// A source over a map: what a Keychain would hold, with no Keychain.
    #[derive(Default)]
    struct MapSource(std::sync::Mutex<std::collections::HashMap<&'static str, String>>);

    impl secrets::HumbleSecretSource for MapSource {
        fn get(&self, slot: secrets::HumbleSlot) -> Result<Option<String>, String> {
            Ok(self.0.lock().unwrap().get(slot.word()).cloned())
        }
        fn set(&self, slot: secrets::HumbleSlot, value: &str) -> Result<(), String> {
            self.0
                .lock()
                .unwrap()
                .insert(slot.word(), value.to_string());
            Ok(())
        }
        fn delete(&self, slot: secrets::HumbleSlot) -> Result<(), String> {
            self.0.lock().unwrap().remove(slot.word());
            Ok(())
        }
        fn available(&self) -> Result<bool, String> {
            Ok(true)
        }
    }

    fn migration_ctx(shutdown: Shutdown, home: &gamelib_testutil::FakeHome) -> Arc<HumbleCtx> {
        let config = home.root().join("humble_store");
        std::fs::create_dir_all(&config).unwrap();
        std::fs::write(
            config.join("config.json"),
            "{
	\"sessionCookie\": \"fake-secret-value-0001\",
	\"encryptionDegraded\": true
}",
        )
        .unwrap();
        Arc::new(
            HumbleCtx::new(
                Arc::new(StoreHost::new()),
                home.root().to_path_buf(),
                Arc::new(SystemClock),
                ctx::Platform::Linux,
                shutdown,
                Arc::new(http::NoHttp),
            )
            .with_secrets(Arc::new(MapSource::default())),
        )
    }

    /// The word the boot log line carries, from a migration that runs to its end.
    #[test]
    fn the_boot_migration_reports_one_word_and_releases_its_registrant() {
        let home = gamelib_testutil::FakeHome::new("humble-migrate-");
        let shutdown = Shutdown::new();
        let ctx = migration_ctx(shutdown.clone(), &home);
        let (tx, rx) = std::sync::mpsc::channel();
        spawn_humble_migration(Arc::clone(&ctx), HUMBLE_MIGRATION_BOUND, move |word| {
            let _ = tx.send(word);
        })
        .unwrap();
        assert_eq!(rx.recv_timeout(Duration::from_secs(20)), Ok("migrated"));
        // The plaintext went to the source and out of the config.
        let config =
            std::fs::read_to_string(home.root().join("humble_store").join("config.json")).unwrap();
        assert!(!config.contains("sessionCookie"));
        assert!(config.contains("\"encryptionDegraded\": false"));
        assert!(
            shutdown.drain(Duration::from_secs(5)).is_empty(),
            "the humble-migration registrant is released"
        );
    }

    /// Once shutdown has begun the work is not started at all, and no source call is made.
    #[test]
    fn the_boot_migration_does_not_start_once_shutdown_has_begun() {
        let home = gamelib_testutil::FakeHome::new("humble-migrate-");
        let shutdown = Shutdown::new();
        let ctx = migration_ctx(shutdown.clone(), &home);
        assert!(shutdown.drain(Duration::ZERO).is_empty());
        let (tx, rx) = std::sync::mpsc::channel();
        spawn_humble_migration(ctx, HUMBLE_MIGRATION_BOUND, move |word| {
            let _ = tx.send(word);
        })
        .unwrap();
        assert_eq!(rx.recv_timeout(Duration::from_secs(20)), Ok("shutdown"));
        let config =
            std::fs::read_to_string(home.root().join("humble_store").join("config.json")).unwrap();
        assert!(
            config.contains("fake-secret-value-0001"),
            "the plaintext is untouched"
        );
    }

    /// Records every line the crate wrote.
    #[derive(Default)]
    struct RecordingLog(std::sync::Mutex<Vec<String>>);

    impl ctx::HumbleLog for RecordingLog {
        fn info(&self, line: &str) {
            self.0.lock().unwrap().push(format!("info {line}"));
        }
        fn warn(&self, line: &str) {
            self.0.lock().unwrap().push(format!("warn {line}"));
        }
        fn error(&self, line: &str) {
            self.0.lock().unwrap().push(format!("error {line}"));
        }
    }

    /// The values a log line must never carry (T-94-24).
    const SECRETS: [&str; 3] = [
        "https://www.humblebundle.com/api/v1/order/GKSECRET?key=SECRET-KEY-VALUE",
        "_simpleauth_sess=SECRET-COOKIE-VALUE",
        "ABCDE-FGHIJ-KLMNO",
    ];

    #[tokio::test]
    async fn a_log_line_an_op_writes_is_fixed_text_with_no_url_cookie_or_key() {
        let log = Arc::new(RecordingLog::default());
        let args: Vec<Value> = SECRETS.iter().map(|s| json!({ "value": s })).collect();

        // A panicking op writes a line.
        let panicking = ctx(Shutdown::new()).with_log(log.clone());
        let got = dispatch("humble_test_panic", &args, &panicking).await;
        assert_eq!(got, Err("humble_test_panic:panic".to_string()));

        // An op refused by shutdown writes a line.
        let shutdown = Shutdown::new();
        assert!(shutdown.drain(Duration::ZERO).is_empty());
        let stopped = ctx(shutdown).with_log(log.clone());
        let got = dispatch("humble_test_echo", &args, &stopped).await;
        assert_eq!(got, Err("humble_test_echo:shutdown".to_string()));

        // A refused argument writes none, and its error is fixed text too.
        let refused = ctx(Shutdown::new()).with_log(log.clone());
        let got = dispatch("humble_get_gifted_at", &args, &refused).await;
        assert_eq!(got, Err("humble_get_gifted_at:bad-args".to_string()));

        let lines = log.0.lock().unwrap().clone();
        assert_eq!(
            lines,
            [
                "warn humble_test_panic: panicked",
                "warn humble_test_echo: stopped by shutdown"
            ]
        );
        for line in &lines {
            for secret in SECRETS {
                assert!(!line.contains(secret), "{line} carries a secret");
            }
        }
    }

    #[test]
    fn dispatch_sync_blocks_on_the_crate_runtime_from_a_plain_thread() {
        let got = dispatch_sync(
            "humble_test_echo",
            &[json!({ "n": 3 })],
            &ctx(Shutdown::new()),
        );
        assert_eq!(got, Ok(json!(3)));
    }

    #[tokio::test]
    async fn dispatch_sync_inside_a_runtime_is_wrong_thread() {
        let got = dispatch_sync(
            "humble_test_echo",
            &[json!({ "n": 3 })],
            &ctx(Shutdown::new()),
        );
        assert_eq!(got, Err("humble_test_echo:wrong-thread".to_string()));
    }
}
