//! The bridge install op (Phase 95.2, STM-03): the Rust twin of `installBridgeGame`
//! (`gameInstallBridge.ts`), built part by part. 95.2-03 lands the two pure derivations the op needs
//! ([`root`]); 95.2-05 lays the seams it runs over ([`ports`], [`InstallCtx`] and its slot); 95.2-06 puts the two
//! channels on the wire with the op's entry rules, the depot leg ([`flow`]) and the owed finish ([`finish`]); the
//! rest of the flow lands in 95.2-07 to 95.2-10 (D-03).
//!
//! The context lives in its own slot, not in [`crate::ports::BridgeCtx`] (built as a literal in eleven places),
//! as the redist context does. Before [`install`] ran, [`current`] is `None`.
//!
//! The op (95.2-06). `steambridge_install` decodes [`InstallArgs`] strictly (`ops.rs`), then [`install_op`]
//! applies the entry rules in order, mirroring the redist op: the per-game rule (the bottle is the one
//! `bridge_bottle_name_for(appId)` names and the bottle is never an argument, so the bare shared bottle can never
//! be addressed, T-95.2-10), the context, shutdown, the platform gate (off macOS the op answers
//! [`NOT_MACOS`] and touches nothing), `track_op` for the whole op (so `steaminstall_cancel` by app id and a quit
//! reach it, before any read, T-95.2-13), and one flight per app id (Pitfall 7: a second call for the same app
//! joins the first and gets its answer, running no step).
//!
//! The cancel-before-register window (a cancel that arrives before `track_op` ran) stays open: todo
//! `2026-12-04-steam-cancel-before-op-registers-is-lost-in-rust`. It is not claimed fixed here.
//!
//! Secret hygiene (T-28-04): no type here derives `Debug`, and nothing formats an argument, a path or a record.

/// The owed-finish table and the finish (95.2-06).
pub mod finish;
/// The flow: the depot leg, placement, the DRM signal, the redists and the owed finish (95.2-06 to 95.2-08).
pub mod flow;
/// The seams the op runs over (95.2-05).
pub mod ports;
/// The game's install root from the resolved exe, and the bridge mode from the DRM signal (95.2-03).
pub mod root;
#[cfg(test)]
pub(crate) mod test_fakes;

use std::collections::BTreeMap;
use std::panic::{catch_unwind, AssertUnwindSafe};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::{Arc, Condvar, Mutex, RwLock};

use gamelib_core::shutdown::Shutdown;
use gamelib_steaminstall::bridge_facts::bridge_bottle_name_for;
use gamelib_steaminstall::ops::track_op;
use gamelib_steaminstall::ports::Frontend;
use serde::Deserialize;
use serde_json::{json, Value};

use crate::ops::{ID_MAX, NOT_READY, SHUTTING_DOWN};
use crate::ports::{BridgeCtx, BridgeEngine};
use crate::redist::BIN_DIR_MAX;
use ports::{DepotInstall, FixReporter, InstallLibrary, InstallPollOps, InstallSteps, Notifier};

/// The finished toast's catalogue key.
pub const INSTALL_FINISHED_KEY: &str = "notify.install.finished";

/// The finished toast's English default.
pub const INSTALL_FINISHED_DEFAULT: &str = "Installation Finished";

/// The job-context word the finishing stage logs under.
pub const FINISHING_CONTEXT: &str = "steam-bridge-finishing";

/// What the install op answers off macOS: it touched nothing.
pub const NOT_MACOS: &str = "steambridge_install:not-macos";

/// `steambridge_install`'s channel name.
pub const INSTALL_OP: &str = "steambridge_install";

/// `steambridge_install_finish`'s channel name.
pub const FINISH_OP: &str = "steambridge_install_finish";

/// The longest `redistSkipped` reason, in UTF-16 code units (zod's `.length`).
pub const REDIST_SKIPPED_MAX: usize = 512;

/// The longest path in the removal facts, in UTF-16 code units.
pub const REMOVAL_PATH_MAX: usize = 4096;

/// The longest protected name in the removal facts, in UTF-16 code units.
pub const REMOVAL_NAME_MAX: usize = 256;

/// The most entries a protected list holds.
pub const REMOVAL_LIST_MAX: usize = 64;

/// Everything the install op runs against.
///
/// No `Debug` derive (T-28-04): the ports and the home path are not for a log line.
#[derive(Clone)]
pub struct InstallCtx {
    /// The in-process depot install.
    pub depot: Arc<dyn DepotInstall>,
    /// The steampoll ops, by name.
    pub poll: Arc<dyn InstallPollOps>,
    /// The owner's library.
    pub library: Arc<dyn InstallLibrary>,
    /// The resolve, place and redist steps, in process.
    pub steps: Arc<dyn InstallSteps>,
    /// The engine's string ops (the bridge removal).
    pub engine: Arc<dyn BridgeEngine>,
    /// The known-fix report.
    pub fixes: Arc<dyn FixReporter>,
    /// The finished toast.
    pub notifier: Arc<dyn Notifier>,
    /// What the renderer and the app-runtime bus see (`gameStatusUpdate`).
    pub frontend: Arc<dyn Frontend>,
    /// The user's home directory.
    pub user_home: PathBuf,
    /// `darwin`, `linux` or `win32`, as the install crate's context carries it.
    pub platform: &'static str,
    /// The app-wide shutdown the install registers with.
    pub shutdown: Shutdown,
}

static SLOT: RwLock<Option<Arc<InstallCtx>>> = RwLock::new(None);

/// Serialises the unit tests that touch the slot.
#[cfg(test)]
pub(crate) static SLOT_TURN: std::sync::Mutex<()> = std::sync::Mutex::new(());

/// Installs the process's one install context. Installing does no I/O. `false` when one is already installed
/// (the first stays).
pub fn install(ctx: Arc<InstallCtx>) -> bool {
    let mut slot = SLOT.write().unwrap_or_else(|e| e.into_inner());
    if slot.is_some() {
        return false;
    }
    *slot = Some(ctx);
    true
}

/// The installed context, `None` before the shell's boot installed it.
pub fn current() -> Option<Arc<InstallCtx>> {
    SLOT.read().unwrap_or_else(|e| e.into_inner()).clone()
}

/// Replaces the installed context (a test's own).
pub fn install_for_test(ctx: Arc<InstallCtx>) {
    *SLOT.write().unwrap_or_else(|e| e.into_inner()) = Some(ctx);
}

/// Empties the slot.
pub fn reset_for_test() {
    *SLOT.write().unwrap_or_else(|e| e.into_inner()) = None;
}

fn utf16_len(s: &str) -> usize {
    s.encode_utf16().count()
}

fn bad_args() -> String {
    format!("{INSTALL_OP}:bad-args")
}

/// The facts the bridge removal needs (`removal`): the known installs, this game's key among them and what a
/// removal must never touch. Decoded strictly here, before it can reach the engine op (T-95.2-11).
///
/// The `Debug` derive is deliberately absent (T-28-04): the paths are not for a log line.
#[derive(Clone, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct RemovalFacts {
    /// Every known install, as the engine reads it. Opaque here.
    #[serde(default)]
    pub known_installs: Option<Value>,
    /// This game's own key in `known_installs`.
    pub self_key: String,
    /// Directories a removal must never touch.
    pub protected_roots: Vec<String>,
    /// Directory names a removal must never touch.
    pub protected_names: Vec<String>,
}

impl RemovalFacts {
    /// Every string within its bound (UTF-16 code units, as zod counts) and at most [`REMOVAL_LIST_MAX`]
    /// entries per protected list.
    pub fn within_bounds(&self) -> bool {
        utf16_len(&self.self_key) <= REMOVAL_PATH_MAX
            && self.protected_roots.len() <= REMOVAL_LIST_MAX
            && self.protected_names.len() <= REMOVAL_LIST_MAX
            && self
                .protected_roots
                .iter()
                .all(|p| utf16_len(p) <= REMOVAL_PATH_MAX)
            && self
                .protected_names
                .iter()
                .all(|n| utf16_len(n) <= REMOVAL_NAME_MAX)
    }
}

/// `steambridge_install`'s one argument object. The bottle is not an argument: it is derived from the numeric
/// app id, and `bottleSettings.wineCrossoverBottle` is only checked against it.
///
/// The `Debug` derive is deliberately absent (T-28-04): `installArgs`, `bottleSettings` and `wineserverBinDir`
/// can carry paths.
#[derive(Clone, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct InstallArgs {
    pub app_id: String,
    /// The TS `InstallArgs` the queue sends, passed to the depot port unchanged.
    pub install_args: serde_json::Map<String, Value>,
    /// The game's bottle settings, an object. Opaque but for `wineCrossoverBottle`. Exactly one of this and
    /// [`InstallArgs::redist_skipped`] is sent.
    #[serde(default)]
    pub bottle_settings: Option<Value>,
    /// The wineserver's bin directory for the session end, absolute. Only valid with `bottle_settings`.
    #[serde(default)]
    pub wineserver_bin_dir: Option<String>,
    /// Why the redist pass is skipped (the caller's reason), sent instead of `bottle_settings`.
    #[serde(default)]
    pub redist_skipped: Option<String>,
    /// The bridge removal's facts.
    pub removal: RemovalFacts,
}

impl InstallArgs {
    /// Every string within its bound (UTF-16 code units, as zod counts); exactly one of `bottleSettings` and
    /// `redistSkipped`; `wineserverBinDir`, when sent, with settings, absolute and free of NUL; the removal facts
    /// within their bounds.
    pub fn within_bounds(&self) -> bool {
        utf16_len(&self.app_id) <= ID_MAX
            && self.bottle_settings.is_some() != self.redist_skipped.is_some()
            && self
                .redist_skipped
                .as_deref()
                .is_none_or(|reason| utf16_len(reason) <= REDIST_SKIPPED_MAX)
            && self.wineserver_bin_dir.as_deref().is_none_or(|dir| {
                self.bottle_settings.is_some()
                    && utf16_len(dir) <= BIN_DIR_MAX
                    && !dir.contains('\0')
                    && Path::new(dir).is_absolute()
            })
            && self.removal.within_bounds()
    }

    /// The per-game rule: the per-game bottle name the numeric app id names, `None` unless
    /// `bottleSettings`, when sent, names exactly that bottle in `wineCrossoverBottle`. A non-numeric app id
    /// names no bottle.
    pub fn per_game_bottle(&self) -> Option<String> {
        let name = bridge_bottle_name_for(&self.app_id)?;
        let Some(settings) = &self.bottle_settings else {
            return Some(name);
        };
        let given = settings.as_object()?.get("wineCrossoverBottle")?.as_str()?;
        (given == name).then_some(name)
    }

    /// The bottle name when every entry rule that needs no context holds.
    fn valid_bottle(&self) -> Option<String> {
        if !self.within_bounds() {
            return None;
        }
        self.per_game_bottle()
    }
}

/// `steambridge_install_finish`'s one argument object.
#[derive(Clone, Debug, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct FinishArgs {
    pub app_id: String,
}

/// What an install answers to its caller: the op's wire answer, or the op's own error word.
type Answer = Result<Value, String>;

/// One install in flight for one app id (one bottle per app id).
struct Flight {
    /// The leader's answer, set once when it ends (a panic included).
    answer: Mutex<Option<Answer>>,
    done: Condvar,
    /// How many callers joined this install (a test waits on it).
    joined: AtomicUsize,
}

impl Flight {
    /// Blocks until the leader answered.
    fn wait(&self) -> Answer {
        let mut slot = self.answer.lock().unwrap_or_else(|e| e.into_inner());
        loop {
            if let Some(answer) = slot.as_ref() {
                return answer.clone();
            }
            slot = self.done.wait(slot).unwrap_or_else(|e| e.into_inner());
        }
    }
}

/// The installs in flight, by app id. An entry lives exactly as long as its leader's [`Lead`] guard.
static FLIGHTS: Mutex<BTreeMap<String, Arc<Flight>>> = Mutex::new(BTreeMap::new());

/// The leader's guard. On drop (a return or an unwind) it removes the flight, so nobody arriving later joins a
/// finished install, then publishes the answer and wakes every joiner. An install that panicked publishes an
/// error word, so no joiner waits forever.
struct Lead<'a> {
    app_id: &'a str,
    flight: Arc<Flight>,
    answer: Option<Answer>,
}

impl Drop for Lead<'_> {
    fn drop(&mut self) {
        {
            let mut table = FLIGHTS.lock().unwrap_or_else(|e| e.into_inner());
            if table
                .get(self.app_id)
                .is_some_and(|f| Arc::ptr_eq(f, &self.flight))
            {
                table.remove(self.app_id);
            }
        }
        let answer = self
            .answer
            .take()
            .unwrap_or_else(|| Err(format!("{INSTALL_OP}:panic")));
        *self.flight.answer.lock().unwrap_or_else(|e| e.into_inner()) = Some(answer);
        self.flight.done.notify_all();
    }
}

/// Runs `install` as the one install in flight for `app_id`, or joins the one that is (Pitfall 7). `install` runs
/// at most once, and only on the caller that leads.
fn single_flight(app_id: &str, install: impl FnOnce() -> Answer) -> Answer {
    let flight = {
        let mut table = FLIGHTS.lock().unwrap_or_else(|e| e.into_inner());
        if let Some(flight) = table.get(app_id).cloned() {
            flight.joined.fetch_add(1, Ordering::SeqCst);
            flight
        } else {
            let flight = Arc::new(Flight {
                answer: Mutex::new(None),
                done: Condvar::new(),
                joined: AtomicUsize::new(0),
            });
            table.insert(app_id.to_string(), flight.clone());
            drop(table);
            let mut lead = Lead {
                app_id,
                flight,
                answer: None,
            };
            let answer = install();
            lead.answer = Some(answer.clone());
            return answer;
        }
    };
    flight.wait()
}

/// How many callers joined the install in flight for `app_id`, `None` when nothing is in flight. A test that
/// replays a join waits on it; it carries no wire meaning.
#[doc(hidden)]
pub fn flight_joiners(app_id: &str) -> Option<usize> {
    FLIGHTS
        .lock()
        .unwrap_or_else(|e| e.into_inner())
        .get(app_id)
        .map(|f| f.joined.load(Ordering::SeqCst))
}

/// `steambridge_install` over the installed install context (`NOT_READY` before the shell's boot). The per-game
/// rule runs first, so a payload naming another bottle is `bad-args` whether or not a context exists.
pub fn install_op(bridge: &BridgeCtx, args: &InstallArgs) -> Result<Value, String> {
    args.valid_bottle().ok_or_else(bad_args)?;
    let ctx = current().ok_or_else(|| NOT_READY.to_string())?;
    install_op_with(bridge, &ctx, args)
}

/// [`install_op`] over an explicit context (a test's own).
pub fn install_op_with(
    bridge: &BridgeCtx,
    ctx: &InstallCtx,
    args: &InstallArgs,
) -> Result<Value, String> {
    // The per-game rule first, on every platform: a payload naming any other bottle is refused the same way
    // everywhere, and the refusal reads no context.
    let Some(bottle) = args.valid_bottle() else {
        return Err(bad_args());
    };
    if ctx.shutdown.token().is_cancelled() {
        return Err(SHUTTING_DOWN.to_string());
    }
    if ctx.platform != "darwin" {
        return Err(NOT_MACOS.to_string());
    }
    // Registered before any read or spawn: a cancel by app id and a quit both reach the run from here.
    let tracked = track_op(&ctx.shutdown, "bridge install", &args.app_id);
    single_flight(&args.app_id, || {
        // A finish still owed for this app is stale: its install is over and this one sends its own frames. The
        // table never holds two records for one app, and the stale one sends nothing (T-95.2-21).
        finish::supersede(&args.app_id);
        // A panic anywhere in the flow has already ended the install on the renderer (the flow's terminal
        // guard sent the one `done`); here it becomes the op's `panic` word, so a caller and every joiner get an
        // answer instead of an unwinding dispatcher (Pitfall 1).
        catch_unwind(AssertUnwindSafe(|| {
            flow::run(bridge, ctx, args, &bottle, tracked.token())
        }))
        .map_err(|_| {
            log::error!("{INSTALL_OP}: the install panicked");
            format!("{INSTALL_OP}:panic")
        })
    })
}

/// `steambridge_install_finish` over the installed install context (`NOT_READY` before the shell's boot):
/// `{ sent }`, true when an install owed a finish and this call settled it.
pub fn finish_op(args: &FinishArgs) -> Result<Value, String> {
    finish_args_valid(args)?;
    let ctx = current().ok_or_else(|| NOT_READY.to_string())?;
    finish_op_with(&ctx, args)
}

/// [`finish_op`] over an explicit context (a test's own).
pub fn finish_op_with(ctx: &InstallCtx, args: &FinishArgs) -> Result<Value, String> {
    finish_args_valid(args)?;
    Ok(json!({ "sent": finish::finish(ctx, &args.app_id) }))
}

fn finish_args_valid(args: &FinishArgs) -> Result<(), String> {
    if utf16_len(&args.app_id) > ID_MAX || bridge_bottle_name_for(&args.app_id).is_none() {
        return Err(format!("{FINISH_OP}:bad-args"));
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::test_fakes::{bridge_ctx, install_call, Fake};
    use super::*;
    use gamelib_steaminstall::ops::cancel_tracked_app;
    use std::sync::mpsc::channel;
    use std::time::{Duration, Instant};

    fn decode(v: Value) -> Result<InstallArgs, serde_json::Error> {
        serde_json::from_value(v)
    }

    fn call(fake: &Arc<Fake>, platform: &'static str, v: Value) -> Result<Value, String> {
        let args = decode(v).map_err(|_| bad_args())?;
        install_op_with(&bridge_ctx(), &fake.ctx(platform), &args)
    }

    fn with(app: &str, key: &str, value: Value) -> Value {
        let mut v = install_call(app);
        v[key] = value;
        v
    }

    fn without(app: &str, key: &str) -> Value {
        let mut v = install_call(app);
        v.as_object_mut().unwrap().remove(key);
        v
    }

    #[test]
    fn the_slot_is_empty_before_install_and_keeps_the_first_context() {
        let _turn = SLOT_TURN.lock().unwrap_or_else(|e| e.into_inner());
        reset_for_test();
        assert!(current().is_none());
        let fake = Fake::new();
        assert!(install(Arc::new(fake.ctx("darwin"))));
        assert!(
            !install(Arc::new(fake.ctx("linux"))),
            "the second install is refused"
        );
        assert_eq!(current().expect("installed").platform, "darwin");
        install_for_test(Arc::new(fake.ctx("win32")));
        assert_eq!(current().expect("replaced").platform, "win32");
        reset_for_test();
        assert!(current().is_none());
    }

    #[test]
    fn the_toast_constants_are_the_catalogue_key_and_its_english_default() {
        assert_eq!(INSTALL_FINISHED_KEY, "notify.install.finished");
        assert_eq!(INSTALL_FINISHED_DEFAULT, "Installation Finished");
        assert_eq!(FINISHING_CONTEXT, "steam-bridge-finishing");
    }

    #[test]
    fn a_good_payload_decodes_and_every_bad_one_is_refused_without_touching_anything() {
        let mut bad: Vec<(&str, Value)> = vec![
            ("an unknown member", with("700100", "bottle", json!("../x"))),
            (
                "a planted bottle name",
                with("700100", "bottleName", json!("GameLibSteamBridge-1")),
            ),
            ("a non-digit app id", install_call("7x")),
            ("an empty app id", install_call("")),
            ("an over-long app id", install_call(&"9".repeat(ID_MAX + 1))),
            (
                "both settings and a skip reason",
                with("700100", "redistSkipped", json!("no redists")),
            ),
            ("neither", without("700100", "bottleSettings")),
            (
                "a settings bottle for another app",
                with(
                    "700100",
                    "bottleSettings",
                    json!({ "wineCrossoverBottle": "GameLibSteamBridge-700101" }),
                ),
            ),
            (
                "the bare shared bottle",
                with(
                    "700100",
                    "bottleSettings",
                    json!({ "wineCrossoverBottle": "GameLibSteamBridge" }),
                ),
            ),
            (
                "any other bottle",
                with(
                    "700100",
                    "bottleSettings",
                    json!({ "wineCrossoverBottle": "Steam" }),
                ),
            ),
            (
                "settings with no bottle",
                with("700100", "bottleSettings", json!({})),
            ),
            (
                "settings that are not an object",
                with("700100", "bottleSettings", json!("x")),
            ),
            (
                "a relative bin dir",
                with("700100", "wineserverBinDir", json!("relative/bin")),
            ),
            (
                "a NUL in the bin dir",
                with("700100", "wineserverBinDir", json!("/opt/cx\0/bin")),
            ),
            (
                "an over-long bin dir",
                with(
                    "700100",
                    "wineserverBinDir",
                    json!(format!("/{}", "a".repeat(4096))),
                ),
            ),
            ("a missing removal", without("700100", "removal")),
            ("a null removal", with("700100", "removal", json!(null))),
            ("a missing install args", without("700100", "installArgs")),
            (
                "install args that are not an object",
                with("700100", "installArgs", json!([])),
            ),
            (
                "an unknown removal member",
                with(
                    "700100",
                    "removal",
                    json!({ "selfKey": "k", "protectedRoots": [], "protectedNames": [], "x": 1 }),
                ),
            ),
            (
                "a removal without a self key",
                with(
                    "700100",
                    "removal",
                    json!({ "protectedRoots": [], "protectedNames": [] }),
                ),
            ),
            (
                "an over-long protected list",
                with(
                    "700100",
                    "removal",
                    json!({ "selfKey": "k", "protectedRoots": vec!["/a"; REMOVAL_LIST_MAX + 1], "protectedNames": [] }),
                ),
            ),
            (
                "an over-long protected name",
                with(
                    "700100",
                    "removal",
                    json!({ "selfKey": "k", "protectedRoots": [], "protectedNames": ["n".repeat(REMOVAL_NAME_MAX + 1)] }),
                ),
            ),
            (
                "an over-long self key",
                with(
                    "700100",
                    "removal",
                    json!({ "selfKey": "k".repeat(REMOVAL_PATH_MAX + 1), "protectedRoots": [], "protectedNames": [] }),
                ),
            ),
            ("a skip reason that is over-long", {
                let mut v = without("700100", "bottleSettings");
                v["redistSkipped"] = json!("r".repeat(REDIST_SKIPPED_MAX + 1));
                v
            }),
            ("a bin dir with no settings", {
                let mut v = without("700100", "bottleSettings");
                v["redistSkipped"] = json!("no redists");
                v["wineserverBinDir"] = json!("/opt/cx/bin");
                v
            }),
        ];
        bad.push((
            "a number for the app id",
            with("700100", "appId", json!(700100)),
        ));
        for (what, v) in bad {
            let fake = Fake::new();
            let out = call(&fake, "darwin", v);
            assert_eq!(
                out,
                Err("steambridge_install:bad-args".to_string()),
                "{what}"
            );
            assert!(fake.nothing_sent(), "{what}");
            assert_eq!(fake.depot_count(), 0, "{what}");
        }
        // The good shapes: settings with a bin dir, and a skip reason instead of settings.
        let good_a = with("700100", "wineserverBinDir", json!("/opt/cx/bin"));
        let mut good_b = without("700100", "bottleSettings");
        good_b["redistSkipped"] = json!("no redists");
        for v in [install_call("700100"), good_a, good_b] {
            let fake = Fake::new();
            assert!(call(&fake, "darwin", v).is_ok());
        }
    }

    #[test]
    fn the_refusal_reads_no_context_and_beats_every_other_rule() {
        // The per-game rule answers bad-args even off macOS and after shutdown began.
        let fake = Fake::new();
        let args = decode(install_call("7x")).unwrap();
        let shutdown = Shutdown::new();
        assert!(shutdown.drain(Duration::ZERO).is_empty());
        let ctx = fake.ctx_with("linux", shutdown);
        assert_eq!(
            install_op_with(&bridge_ctx(), &ctx, &args),
            Err("steambridge_install:bad-args".to_string())
        );
        assert!(fake.nothing_sent());
    }

    #[test]
    fn off_macos_the_op_answers_not_macos_and_touches_nothing() {
        for platform in ["linux", "win32"] {
            let fake = Fake::new();
            assert_eq!(
                call(&fake, platform, install_call("700101")),
                Err(NOT_MACOS.to_string())
            );
            assert!(fake.nothing_sent());
            assert_eq!(fake.depot_count(), 0);
            assert_eq!(flight_joiners("700101"), None);
        }
        assert_eq!(NOT_MACOS, "steambridge_install:not-macos");
    }

    #[test]
    fn the_op_answers_not_ready_before_the_install_boot() {
        let _turn = SLOT_TURN.lock().unwrap_or_else(|e| e.into_inner());
        reset_for_test();
        let args = decode(install_call("700102")).unwrap();
        assert_eq!(install_op(&bridge_ctx(), &args), Err(NOT_READY.to_string()));
        let finish = FinishArgs {
            app_id: "700102".to_string(),
        };
        assert_eq!(finish_op(&finish), Err(NOT_READY.to_string()));
    }

    #[test]
    fn the_op_over_the_installed_slot_runs_the_flow() {
        let _turn = SLOT_TURN.lock().unwrap_or_else(|e| e.into_inner());
        let fake = Fake::new();
        install_for_test(Arc::new(fake.ctx("darwin")));
        let args = decode(install_call("700103")).unwrap();
        let out = install_op(&bridge_ctx(), &args).expect("answered");
        reset_for_test();
        assert_eq!(out["result"]["status"], "done");
        assert_eq!(fake.depot_count(), 1);
    }

    #[test]
    fn after_shutdown_began_the_op_is_refused_and_does_nothing() {
        let fake = Fake::new();
        let shutdown = Shutdown::new();
        assert!(shutdown.drain(Duration::ZERO).is_empty());
        let ctx = fake.ctx_with("darwin", shutdown);
        let args = decode(install_call("700104")).unwrap();
        assert_eq!(
            install_op_with(&bridge_ctx(), &ctx, &args),
            Err(SHUTTING_DOWN.to_string())
        );
        assert!(fake.nothing_sent());
        assert_eq!(fake.depot_count(), 0);
    }

    #[test]
    fn the_op_is_tracked_so_a_cancel_by_app_id_reaches_it() {
        let fake = Fake::new();
        let (entered_tx, entered_rx) = channel();
        let (release_tx, release_rx) = channel();
        *fake.gate.lock().unwrap() = Some(test_fakes::Gate {
            entered: entered_tx,
            release: release_rx,
        });
        let worker = {
            let fake = fake.clone();
            std::thread::spawn(move || call(&fake, "darwin", install_call("700105")))
        };
        entered_rx
            .recv_timeout(Duration::from_secs(10))
            .expect("the depot was entered");
        assert_eq!(
            cancel_tracked_app("700105"),
            1,
            "the install is registered under its app id"
        );
        release_tx.send(()).unwrap();
        assert!(worker.join().expect("the op returned").is_ok());
    }

    #[test]
    fn two_callers_on_one_app_run_one_flow_and_get_one_answer() {
        let fake = Fake::new();
        let (entered_tx, entered_rx) = channel();
        let (release_tx, release_rx) = channel();
        *fake.gate.lock().unwrap() = Some(test_fakes::Gate {
            entered: entered_tx,
            release: release_rx,
        });
        let leader = {
            let fake = fake.clone();
            std::thread::spawn(move || call(&fake, "darwin", install_call("700106")))
        };
        entered_rx
            .recv_timeout(Duration::from_secs(10))
            .expect("the leader is inside the depot");
        let joiner = {
            let fake = fake.clone();
            std::thread::spawn(move || call(&fake, "darwin", install_call("700106")))
        };
        let deadline = Instant::now() + Duration::from_secs(10);
        while flight_joiners("700106") != Some(1) {
            assert!(Instant::now() < deadline, "the second caller never joined");
            std::thread::sleep(Duration::from_millis(5));
        }
        release_tx.send(()).unwrap();
        let first = leader.join().expect("leader returned");
        let second = joiner.join().expect("joiner returned");
        assert_eq!(first, second);
        assert!(first.is_ok());
        assert_eq!(fake.depot_count(), 1, "the depot port is called once");
        assert_eq!(flight_joiners("700106"), None, "the flight is over");
        // A later call is a new install, not a join.
        assert!(call(&fake, "darwin", install_call("700106")).is_ok());
        assert_eq!(fake.depot_count(), 2);
    }

    #[test]
    fn a_panicking_install_answers_the_panic_word_and_leaves_no_flight_behind() {
        let fake = Fake::new();
        fake.depot_panics
            .store(true, std::sync::atomic::Ordering::SeqCst);
        let result = call(&fake, "darwin", install_call("700107"));
        assert_eq!(result, Err("steambridge_install:panic".to_string()));
        assert_eq!(flight_joiners("700107"), None);
        fake.depot_panics
            .store(false, std::sync::atomic::Ordering::SeqCst);
        assert!(call(&fake, "darwin", install_call("700107")).is_ok());
    }

    #[test]
    fn a_new_install_supersedes_a_stale_owed_finish_without_a_frame_and_owes_its_own() {
        let fake = Fake::new();
        let ctx = fake.ctx("darwin");
        finish::owe(&ctx, "700109");
        let args = decode(install_call("700109")).unwrap();
        // The stale record is gone before the new run sends anything, and the run owes exactly its own.
        assert!(install_op_with(&bridge_ctx(), &ctx, &args).is_ok());
        assert_eq!(finish::owed_count_for("700109"), 1);
        let statuses = fake.statuses();
        assert!(
            !statuses.contains(&"done".to_string()),
            "the stale record sent a frame: {statuses:?}"
        );
        assert_eq!(fake.toasts.lock().unwrap().len(), 0);
        // One finish settles the new run's record, and that was the only record there was.
        assert!(finish::finish(&ctx, "700109"));
        assert!(!finish::finish(&ctx, "700109"));
        assert_eq!(
            fake.statuses()
                .iter()
                .filter(|s| s.as_str() == "done")
                .count(),
            1
        );
    }

    #[test]
    fn a_new_install_that_fails_still_leaves_no_stale_record_behind() {
        let fake = Fake::new();
        let ctx = fake.ctx("darwin");
        finish::owe(&ctx, "700110");
        *fake.depot_answer.lock().unwrap() =
            Ok(json!({ "result": { "status": "error", "error": "no" } }));
        let args = decode(install_call("700110")).unwrap();
        assert!(install_op_with(&bridge_ctx(), &ctx, &args).is_ok());
        assert_eq!(finish::owed_count_for("700110"), 0, "owes nothing");
        // Only the failed run's own terminal `done`: the stale record added none.
        assert_eq!(fake.statuses(), vec!["done".to_string()]);
    }

    #[test]
    fn a_joiner_does_not_supersede_the_leaders_finish() {
        // The supersede runs inside the leader only: a call that joins a flight runs no step at all.
        let fake = Fake::new();
        let (entered_tx, entered_rx) = channel();
        let (release_tx, release_rx) = channel();
        *fake.gate.lock().unwrap() = Some(test_fakes::Gate {
            entered: entered_tx,
            release: release_rx,
        });
        let leader = {
            let fake = fake.clone();
            std::thread::spawn(move || call(&fake, "darwin", install_call("700111")))
        };
        entered_rx
            .recv_timeout(Duration::from_secs(10))
            .expect("the leader is inside the depot");
        let ctx = fake.ctx("darwin");
        finish::owe(&ctx, "700111");
        let joiner = {
            let fake = fake.clone();
            std::thread::spawn(move || call(&fake, "darwin", install_call("700111")))
        };
        let deadline = Instant::now() + Duration::from_secs(10);
        while flight_joiners("700111") != Some(1) {
            assert!(Instant::now() < deadline, "the second caller never joined");
            std::thread::sleep(Duration::from_millis(5));
        }
        // The joiner is parked on the leader: the record owed meanwhile is still there.
        assert_eq!(finish::owed_count_for("700111"), 1);
        release_tx.send(()).unwrap();
        assert!(leader.join().expect("leader").is_ok());
        assert!(joiner.join().expect("joiner").is_ok());
        assert_eq!(finish::owed_count_for("700111"), 1, "one record, never two");
        let _ = finish::supersede("700111");
    }

    #[test]
    fn a_finished_download_runs_resolve_place_and_the_redist_and_no_engine_or_fix_report() {
        let fake = Fake::new();
        let out = call(&fake, "darwin", install_call("700108")).unwrap();
        assert_eq!(out["drmPrefetch"], Value::Null);
        assert_eq!(
            fake.step_calls.load(std::sync::atomic::Ordering::SeqCst),
            3,
            "resolve, place and the redist run; a clean placement reports nothing and removes nothing"
        );
        assert!(fake.engine_calls.lock().unwrap().is_empty());
        assert!(fake.ceg_reports.lock().unwrap().is_empty());
    }
}
