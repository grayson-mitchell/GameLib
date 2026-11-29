//! Op table for the shell. Every op takes one JSON object (camelCase, `deny_unknown_fields`) and answers a
//! camelCase JSON value; `Err` is only a bad-args (`{op}:bad-args`), an unknown op, a missing owner
//! (`{op}:no-owner`), a wrong thread (`{op}:wrong-thread`) or a panic (`{op}:panic`), the conventions of
//! `gamelib_steampoll::dispatch`.
//!
//! Arguments are validated before any state is touched (V5, T-89-19): an appId is one to ten ASCII
//! digits, every string has a bound, and an unknown field is refused. Checking comes before the owner is
//! looked up, so a bad call answers bad-args whether or not an owner is installed.
//!
//! Every write op answers `{ rev, entry }` (or the reply struct of its own group): the owner's `rev`
//! after the op and the entry it left, so the TS mirror can apply the reply before the call resolves
//! (D-02).
//!
//! Threading: the shell calls `dispatch` on a worker thread, never from inside a tokio runtime. An async
//! op (`steamlib_reconcile`) blocks on the runtime the owner was opened on and answers `{op}:wrong-thread`
//! when called from inside one.

use serde::de::DeserializeOwned;
use serde::Deserialize;
use serde_json::{json, Value};

use crate::groups::{AcfSource, InstallFields};
use crate::owner::{OpReply, Owner};
use crate::persist::PersistClass;

/// Ops reachable from the shell. Keep sorted.
pub const OPS: &[&str] = &["steamlib_install_set"];

/// The longest path the wire accepts (the zod schema's bound).
pub const MAX_PATH_LEN: usize = 65_536;
/// The longest size or build string the wire accepts.
pub const MAX_SHORT_LEN: usize = 256;

/// The process-wide facade: the one owner the shell installs at boot.
pub mod facade {
    use std::sync::Mutex;

    use crate::owner::Owner;

    static SLOT: Mutex<Option<Owner>> = Mutex::new(None);

    fn slot() -> std::sync::MutexGuard<'static, Option<Owner>> {
        SLOT.lock().unwrap_or_else(|e| e.into_inner())
    }

    /// Installs the owner once per process. `false` when one is already installed.
    pub fn install(owner: Owner) -> bool {
        let mut slot = slot();
        if slot.is_some() {
            return false;
        }
        *slot = Some(owner);
        true
    }

    /// The installed owner (a cheap clone), `None` before `install`.
    pub fn current() -> Option<Owner> {
        slot().clone()
    }

    /// Replaces any installed owner (tests).
    pub fn install_for_test(owner: Owner) {
        *slot() = Some(owner);
    }

    /// Drops the installed owner (tests).
    pub fn reset_for_test() {
        *slot() = None;
    }
}

fn bad_args(op: &str) -> String {
    format!("{op}:bad-args")
}

fn parse<T: DeserializeOwned>(op: &str, args: &[Value]) -> Result<T, String> {
    let first = args.first().ok_or_else(|| bad_args(op))?;
    serde_json::from_value(first.clone()).map_err(|_| bad_args(op))
}

fn owner(op: &str) -> Result<Owner, String> {
    facade::current().ok_or_else(|| format!("{op}:no-owner"))
}

/// `^\d{1,10}$`.
fn numeric_app_id(op: &str, app_id: &str) -> Result<(), String> {
    if (1..=10).contains(&app_id.len()) && app_id.bytes().all(|b| b.is_ascii_digit()) {
        Ok(())
    } else {
        Err(bad_args(op))
    }
}

/// A string no longer than `max` characters.
fn bounded(op: &str, text: &str, max: usize) -> Result<(), String> {
    if text.chars().count() <= max {
        Ok(())
    } else {
        Err(bad_args(op))
    }
}

/// `{ rev, entry }`: the owner's `rev` after the op and the entry it left (`null` when the owner holds
/// none).
fn op_reply(reply: OpReply) -> Value {
    json!({
        "rev": reply.rev,
        "entry": reply.entry.map(|e| e.to_value()).unwrap_or(Value::Null),
    })
}

/// The `source` a wire call names.
#[derive(Deserialize, Clone, Copy)]
#[serde(rename_all = "lowercase")]
enum WireSource {
    Native,
    Bottle,
    Bridge,
}

impl From<WireSource> for AcfSource {
    fn from(source: WireSource) -> AcfSource {
        match source {
            WireSource::Native => AcfSource::Native,
            WireSource::Bottle => AcfSource::Bottle,
            WireSource::Bridge => AcfSource::Bridge,
        }
    }
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
struct InstallSetArgs {
    app_id: String,
    install_path: String,
    size_on_disk: String,
    #[serde(default)]
    buildid: Option<String>,
    source: WireSource,
}

fn run_op(op: &str, args: &[Value]) -> Result<Value, String> {
    match op {
        "steamlib_install_set" => {
            let a: InstallSetArgs = parse(op, args)?;
            numeric_app_id(op, &a.app_id)?;
            bounded(op, &a.install_path, MAX_PATH_LEN)?;
            bounded(op, &a.size_on_disk, MAX_SHORT_LEN)?;
            if let Some(buildid) = &a.buildid {
                bounded(op, buildid, MAX_SHORT_LEN)?;
            }
            let owner = owner(op)?;
            let fields = InstallFields {
                install_path: a.install_path,
                size_on_disk: a.size_on_disk,
                buildid: a.buildid,
                source: a.source.into(),
            };
            Ok(op_reply(owner.install_set(
                &a.app_id,
                &fields,
                PersistClass::Coalesced,
            )))
        }
        _ => Err(format!("{op}:unknown-op")),
    }
}

/// Runs `op` on the owner the shell installed. Never panics: a panic in an op is `{op}:panic`.
pub fn dispatch(op: &str, args: &[Value]) -> Result<Value, String> {
    std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| run_op(op, args)))
        .unwrap_or_else(|_| Err(format!("{op}:panic")))
}
