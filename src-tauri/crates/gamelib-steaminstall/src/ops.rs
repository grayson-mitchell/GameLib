//! The op dispatcher (90.1-19, SC2): one entry per `steaminstall_*` rustInvoke channel.
//!
//! The shell's handler decodes the generated Args first (the shape zod sent), then hands the raw
//! argument list here, where it is decoded again, strictly: one object, every member known
//! (`deny_unknown_fields` or a key list where the crate's struct flattens), every string bounded in
//! UTF-16 code units (zod's `.length`, so the two sides count alike: the 90 WR-04 class) and every
//! list bounded. A payload that fails answers `<op>:bad-args`; an op the crate does not know answers
//! `<op>:unknown-op`, one before the shell installed the context `steaminstall:not-ready`, and a panic
//! inside an op `<op>:panic`. Nothing here logs an argument, a path, a key or a URL (T-28-04).
//!
//! The settings facts an op reads ([`UpdateSettings`]: `defaultSteamPath`, the Steam bottle) are the
//! shell's, read fresh for each op; they are never part of a TS caller's arguments.
//!
//! Every op is synchronous and runs on the shell's rustInvoke worker thread (the crate's sync-entry
//! rule, `lib.rs`).

use std::panic::AssertUnwindSafe;

use serde_json::{Map, Value};

use crate::install::{self, InstallOpArgs};
use crate::ports::InstallCtx;
use crate::update::UpdateSettings;

/// Every op, sorted: the `steaminstall_*` rustInvoke channels (`RUST_STEAMINSTALL_*` in
/// `sidecarTransport.ts`), one for one.
pub const OPS: &[&str] = &["steaminstall_install"];

/// What an op answers before the shell installed the context.
pub const NOT_READY: &str = "steaminstall:not-ready";

/// The longest path a payload carries, in UTF-16 code units.
pub const PATH_MAX: usize = 65_536;
/// The longest other text (a title, a key, an OS or language word).
pub const TEXT_MAX: usize = 1_024;
/// The longest app id, build id or depot id text. The crate still checks the digits itself, so an
/// invalid id answers the op's own refusal rather than a decode failure.
pub const ID_MAX: usize = 64;
/// The most entries one list (or one object) carries.
pub const LIST_MAX: usize = 20_000;
/// The deepest nesting a payload may have.
const DEPTH_MAX: usize = 16;

/// Members whose strings are paths.
const PATH_KEYS: &[&str] = &[
    "bottleSteamappsRoot",
    "bridgeSteamappsRoot",
    "cacheSteamappsDir",
    "defaultSteamPath",
    "libraryPath",
    "path",
    "protectedRoots",
    "selectPaths",
    "steamRoot",
    "steamappsDir",
    "targetSteamappsDir",
    "targetSteamappsDirOverride",
];

/// Members that carry ids.
const ID_KEYS: &[&str] = &[
    "appId",
    "chosenOptInDlc",
    "depotId",
    "dlcAppId",
    "gameAppId",
    "manifest",
    "optInDepotIds",
    "targetBuild",
];

/// Members the crate passes through whole (the TS `InstallArgs` the queue sends): every string under
/// them takes the path bound, because a member may be a path and the crate does not name them all.
const OPAQUE_KEYS: &[&str] = &["installArgs", "params"];

/// The bound one member's strings take.
#[derive(Clone, Copy)]
enum Bound {
    Path,
    Text,
    Id,
}

impl Bound {
    fn of(key: &str) -> Bound {
        if PATH_KEYS.contains(&key) || OPAQUE_KEYS.contains(&key) {
            Bound::Path
        } else if ID_KEYS.contains(&key) {
            Bound::Id
        } else {
            Bound::Text
        }
    }

    fn max(self) -> usize {
        match self {
            Bound::Path => PATH_MAX,
            Bound::Text => TEXT_MAX,
            Bound::Id => ID_MAX,
        }
    }
}

/// The length zod's `.length` reports: UTF-16 code units, not bytes or chars.
fn utf16_len(s: &str) -> usize {
    s.encode_utf16().count()
}

/// Every string in `value` within its member's bound, every list and object within [`LIST_MAX`], and
/// the nesting within [`DEPTH_MAX`]. `opaque` keeps the path bound for a whole passed-through member.
fn bounded(value: &Value, bound: Bound, opaque: bool, depth: usize) -> bool {
    if depth > DEPTH_MAX {
        return false;
    }
    match value {
        Value::String(s) => utf16_len(s) <= bound.max(),
        Value::Array(items) => {
            items.len() <= LIST_MAX && items.iter().all(|v| bounded(v, bound, opaque, depth + 1))
        }
        Value::Object(map) => {
            map.len() <= LIST_MAX
                && map.iter().all(|(key, v)| {
                    let (inner, opaque) = if opaque {
                        (Bound::Path, true)
                    } else {
                        (Bound::of(key), OPAQUE_KEYS.contains(&key.as_str()))
                    };
                    utf16_len(key) <= TEXT_MAX && bounded(v, inner, opaque, depth + 1)
                })
        }
        _ => true,
    }
}

fn bad_args(op: &str) -> String {
    format!("{op}:bad-args")
}

/// The op's one argument object, bounded.
fn one_object<'a>(op: &str, args: &'a [Value]) -> Result<&'a Map<String, Value>, String> {
    let [Value::Object(map)] = args else {
        return Err(bad_args(op));
    };
    if !bounded(&args[0], Bound::Text, false, 0) {
        return Err(bad_args(op));
    }
    Ok(map)
}

/// `args` decoded through the crate's own strict decoder.
fn decode_with<T>(
    op: &str,
    args: &[Value],
    decoder: impl Fn(&Value) -> Result<T, String>,
) -> Result<T, String> {
    let map = one_object(op, args)?;
    decoder(&Value::Object(map.clone())).map_err(|_| bad_args(op))
}

/// Runs `op` against `ctx`. `ctx` is `None` before the shell installed it ([`crate::ctx::current`]).
pub fn dispatch(
    op: &str,
    ctx: Option<&InstallCtx>,
    settings: &UpdateSettings,
    args: &[Value],
) -> Result<Value, String> {
    if !OPS.contains(&op) {
        return Err(format!("{op}:unknown-op"));
    }
    let Some(ctx) = ctx else {
        return Err(NOT_READY.to_string());
    };
    std::panic::catch_unwind(AssertUnwindSafe(|| route(op, ctx, settings, args)))
        .unwrap_or_else(|_| Err(format!("{op}:panic")))
}

fn route(
    op: &str,
    ctx: &InstallCtx,
    settings: &UpdateSettings,
    args: &[Value],
) -> Result<Value, String> {
    match op {
        "steaminstall_install" => {
            let a: InstallOpArgs = decode_with(op, args, InstallOpArgs::decode)?;
            Ok(install::install(ctx, settings, &a))
        }
        _ => Err(format!("{op}:unknown-op")),
    }
}

/// Cancels every run in flight: the shell's sidecar-EOF and exit hooks. Answers how many it cancelled.
pub fn cancel_all() -> usize {
    install::cancel_all()
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    #[test]
    fn ops_are_sorted_and_unique() {
        let mut sorted = OPS.to_vec();
        sorted.sort_unstable();
        sorted.dedup();
        assert_eq!(sorted, OPS);
    }

    #[test]
    fn an_unknown_op_and_a_missing_context_answer_fixed_words() {
        let settings = UpdateSettings::default();
        assert_eq!(
            dispatch("steaminstall_nope", None, &settings, &[]),
            Err("steaminstall_nope:unknown-op".to_string())
        );
        assert_eq!(
            dispatch("steaminstall_install", None, &settings, &[json!({})]),
            Err(NOT_READY.to_string())
        );
    }

    #[test]
    fn strings_are_counted_in_utf16_units_like_zod() {
        // One astral character is two UTF-16 units and four bytes: zod counts two.
        let astral = "\u{1F600}";
        assert_eq!(utf16_len(astral), 2);
        let at_bound = astral.repeat(ID_MAX / 2);
        let over = format!("{at_bound}x");
        assert!(bounded(
            &json!({ "appId": at_bound }),
            Bound::Text,
            false,
            0
        ));
        assert!(!bounded(&json!({ "appId": over }), Bound::Text, false, 0));
    }

    #[test]
    fn a_path_member_takes_the_path_bound_and_text_the_text_bound() {
        let long = "a".repeat(TEXT_MAX + 1);
        assert!(bounded(&json!({ "path": long }), Bound::Text, false, 0));
        assert!(!bounded(&json!({ "os": long }), Bound::Text, false, 0));
        // Inside a passed-through member every string takes the path bound.
        assert!(bounded(
            &json!({ "installArgs": { "anything": long } }),
            Bound::Text,
            false,
            0
        ));
        let too_long = "a".repeat(PATH_MAX + 1);
        assert!(!bounded(
            &json!({ "installArgs": { "path": too_long } }),
            Bound::Text,
            false,
            0
        ));
    }

    #[test]
    fn lists_and_nesting_are_bounded() {
        let many: Vec<Value> = (0..=LIST_MAX).map(|_| json!(1)).collect();
        assert!(!bounded(&json!({ "x": many }), Bound::Text, false, 0));
        let mut deep = json!(1);
        for _ in 0..=DEPTH_MAX {
            deep = json!([deep]);
        }
        assert!(!bounded(&deep, Bound::Text, false, 0));
    }

    #[test]
    fn a_payload_that_is_not_one_object_is_bad_args() {
        for args in [vec![], vec![json!(1)], vec![json!({}), json!({})]] {
            assert_eq!(
                one_object("steaminstall_install", &args).map(|_| ()),
                Err("steaminstall_install:bad-args".to_string())
            );
        }
    }

    #[test]
    fn install_refuses_an_unknown_member_and_an_unknown_os() {
        for bad in [
            json!({ "appId": "70", "os": "macos", "extra": 1 }),
            json!({ "appId": "70", "os": "amiga" }),
            json!({ "os": "macos" }),
        ] {
            assert!(decode_with("steaminstall_install", &[bad], InstallOpArgs::decode).is_err());
        }
        let ok: InstallOpArgs = decode_with(
            "steaminstall_install",
            &[json!({ "appId": "70", "os": "macos", "installArgs": { "path": "/x" } })],
            InstallOpArgs::decode,
        )
        .expect("decodes");
        assert_eq!(ok.app_id, "70");
    }
}
