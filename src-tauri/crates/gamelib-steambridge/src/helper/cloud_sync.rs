//! The Steam Cloud download before a bridged launch (261230-vn4, D-01, D-02).
//!
//! The bridge helper serves a game's `ISteamRemoteStorage` calls only when it is spawned with `--cloud ready`, and
//! it is spawned that way only after its `--steam-cloud-sync <appId> --wait <seconds>` subcommand answered that this
//! Mac holds the latest files. [`sync_before_launch`] is that one run.
//!
//! **Fail closed.** This protects a person's cloud saves, so the opposite of the other-session guard's rule holds:
//! only a complete `ready: 1` result line from a run that exited `0` is [`CloudVerdict::Ready`]. A missing helper, a
//! hung or failed run, a garbled line, an offline launch and every other answer is [`CloudVerdict::Off`]. Off never
//! stops a launch: it only spawns the helper without the argument.
//!
//! The helper is run through the [`HelperRun`](gamelib_steaminstall::ports::HelperRun) port with a bound, as
//! [`super::other_session`] runs it: the shell's impl spawns through `gamelib-proc`, holds a shutdown registrant for
//! the run and ends the child at the shutdown token, so nothing here spawns a process or starts a timer.
//!
//! Secret hygiene (T-96-22): a log line carries at most the last 300 characters of the helper's stderr and never the
//! helper path.

use std::time::Duration;

use gamelib_steaminstall::ports::HelperOutput;
use serde_json::Value;

use super::other_session::{exit_word, result_is_ok, result_of, stderr_tail};
use super::ports::HelperCtx;
use super::spawn::is_valid_app_id;

/// How long the helper waits for Steam to finish the download (`--wait`, the contract's 1 to 60).
const SYNC_WAIT_S: &str = "30";

/// The outer bound on the helper child, over its own wait with room for Steam's pipe to open and close.
const SYNC_TIMEOUT: Duration = Duration::from_millis(45_000);

/// A download that took this long leaves the other-session reading stale, so it is taken again before the game
/// claims the play slot.
pub(crate) const STALE_GUARD_MS: u64 = 5_000;

/// Why a play session has no Steam Cloud. A closed set.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum CloudOff {
    /// The user's own Steam Cloud switch is off, for the account or for the app.
    CloudDisabled,
    /// This Mac's save and the cloud's differ. The user resolves it in Steam (D-03).
    Conflict,
    /// The download finished without this Mac holding the latest files.
    NotSynced,
    /// Steam refused the download.
    Refused,
    /// Steam did not finish the download within the helper's wait.
    Timeout,
    /// The helper answered that it cannot ask Steam.
    Unavailable,
    /// The helper gave no answer that can be trusted: it did not run, was killed, or printed something else.
    NoAnswer,
    /// The launch is offline.
    Offline,
    /// Not macOS.
    NotMacos,
    /// This build has no helper binary.
    HelperMissing,
    /// The game runs under the identity-only (480) helper, whose Steam calls are not this game's.
    IdentityOnly,
    /// No download was asked for.
    NotAsked,
}

impl CloudOff {
    /// The reason's word, for a log line.
    pub fn as_str(self) -> &'static str {
        match self {
            CloudOff::CloudDisabled => "cloud-disabled",
            CloudOff::Conflict => "conflict",
            CloudOff::NotSynced => "not-synced",
            CloudOff::Refused => "refused",
            CloudOff::Timeout => "timeout",
            CloudOff::Unavailable => "unavailable",
            CloudOff::NoAnswer => "no-answer",
            CloudOff::Offline => "offline",
            CloudOff::NotMacos => "not-macos",
            CloudOff::HelperMissing => "helper-missing",
            CloudOff::IdentityOnly => "identity-only",
            CloudOff::NotAsked => "not-asked",
        }
    }

    /// The reason the helper's `reason` word names, or `None` for a word the contract does not hold.
    fn from_helper(word: &str) -> Option<CloudOff> {
        [
            CloudOff::CloudDisabled,
            CloudOff::Conflict,
            CloudOff::NotSynced,
            CloudOff::Refused,
            CloudOff::Timeout,
        ]
        .into_iter()
        .find(|reason| reason.as_str() == word)
    }
}

/// Whether the game keeps files in Steam Cloud, as far as the download could say.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum HasCloud {
    /// The helper found the game's cloud.
    Yes,
    /// The helper looked and found none.
    No,
    /// Nobody could say: no result line carried the answer.
    Unknown,
}

impl HasCloud {
    /// The result line's `hasCloud`: `1`, `0`, or anything else.
    fn of(value: Option<&Value>) -> HasCloud {
        match value.and_then(Value::as_u64) {
            Some(1) => HasCloud::Yes,
            Some(0) => HasCloud::No,
            _ => HasCloud::Unknown,
        }
    }
}

/// What the download said about one play session.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum CloudVerdict {
    /// This Mac holds the latest cloud files: the helper may serve cloud calls.
    Ready {
        /// Whether the game keeps files in Steam Cloud.
        has_cloud: HasCloud,
    },
    /// The helper serves no cloud calls.
    Off {
        /// Why.
        reason: CloudOff,
        /// Whether the game keeps files in Steam Cloud.
        has_cloud: HasCloud,
    },
}

impl CloudVerdict {
    /// No download was asked for.
    pub const NOT_ASKED: CloudVerdict = CloudVerdict::off(CloudOff::NotAsked);

    /// Off for `reason`, with nothing known about the game's cloud files.
    pub const fn off(reason: CloudOff) -> CloudVerdict {
        CloudVerdict::Off {
            reason,
            has_cloud: HasCloud::Unknown,
        }
    }

    /// The download finished: the only verdict that may pass `--cloud ready`.
    pub fn is_ready(self) -> bool {
        matches!(self, CloudVerdict::Ready { .. })
    }

    /// Whether the game keeps files in Steam Cloud.
    pub fn has_cloud(self) -> HasCloud {
        match self {
            CloudVerdict::Ready { has_cloud } | CloudVerdict::Off { has_cloud, .. } => has_cloud,
        }
    }

    /// Why the user is told the session has no cloud, `None` when there is nothing to tell. The user's own switch is
    /// never told, and neither is a game with no cloud. A game nobody could say that about is told when the download
    /// itself failed to run (the helper unavailable, silent or missing), so a lasting failure is not silent; offline
    /// is not told, since the user knows.
    pub fn to_tell(self) -> Option<CloudOff> {
        match self {
            CloudVerdict::Off {
                reason: CloudOff::CloudDisabled,
                ..
            } => None,
            CloudVerdict::Off {
                reason,
                has_cloud: HasCloud::Yes,
            } => Some(reason),
            CloudVerdict::Off {
                reason:
                    reason @ (CloudOff::Unavailable | CloudOff::NoAnswer | CloudOff::HelperMissing),
                has_cloud: HasCloud::Unknown,
            } => Some(reason),
            _ => None,
        }
    }

    /// The verdict of the identity-only (480) helper that replaces the helper this one was for: never ready. The
    /// user's switch, a conflict and a download that could not run for a game nobody knows about stay as they are,
    /// since each still wants the same telling.
    pub fn identity_only(self) -> CloudVerdict {
        match self {
            CloudVerdict::Off {
                reason: CloudOff::CloudDisabled | CloudOff::Conflict,
                ..
            }
            | CloudVerdict::Off {
                reason: CloudOff::Unavailable | CloudOff::NoAnswer | CloudOff::HelperMissing,
                has_cloud: HasCloud::Unknown,
            } => self,
            _ => CloudVerdict::Off {
                reason: CloudOff::IdentityOnly,
                has_cloud: self.has_cloud(),
            },
        }
    }
}

/// The verdict of one finished run. Ready needs all of it: exit `0`, `result: ok`, `ready: 1`, `reason: synced`.
fn verdict_of(out: &HelperOutput) -> CloudVerdict {
    let Some(parsed) = result_of(out) else {
        return CloudVerdict::off(CloudOff::NoAnswer);
    };
    if matches!(parsed.get("result"), Some(Value::String(s)) if s == "unavailable") {
        return CloudVerdict::off(CloudOff::Unavailable);
    }
    if out.code != Some(0) || !result_is_ok(&parsed) {
        return CloudVerdict::off(CloudOff::NoAnswer);
    }
    let has_cloud = HasCloud::of(parsed.get("hasCloud"));
    let reason = parsed.get("reason").and_then(Value::as_str);
    let ready = parsed.get("ready").and_then(Value::as_u64);
    match (ready, reason) {
        (Some(1), Some("synced")) => CloudVerdict::Ready { has_cloud },
        (Some(0), Some(word)) => CloudVerdict::Off {
            reason: CloudOff::from_helper(word).unwrap_or(CloudOff::NoAnswer),
            has_cloud,
        },
        _ => CloudVerdict::Off {
            reason: CloudOff::NoAnswer,
            has_cloud,
        },
    }
}

/// Why the download cannot be asked at all, in this order: the launch is offline, not macOS, no helper binary, or
/// an appId that is not digits (it goes onto the helper's command line).
fn unaskable(ctx: &HelperCtx, app_id: &str, offline: bool) -> Option<CloudOff> {
    if offline {
        Some(CloudOff::Offline)
    } else if ctx.platform != "darwin" {
        Some(CloudOff::NotMacos)
    } else if ctx.helper_path.is_none() {
        Some(CloudOff::HelperMissing)
    } else if !is_valid_app_id(app_id) {
        Some(CloudOff::NoAnswer)
    } else {
        None
    }
}

/// Asks Steam to download `app_id`'s cloud files and answers whether this Mac now holds the latest ones. Blocking,
/// for up to 45 s. Never panics, never uploads, never resolves a conflict.
pub fn sync_before_launch(ctx: &HelperCtx, app_id: &str, offline: bool) -> CloudVerdict {
    let helper = match (unaskable(ctx, app_id, offline), ctx.helper_path.as_deref()) {
        (None, Some(helper)) => helper,
        (reason, _) => {
            let reason = reason.unwrap_or(CloudOff::HelperMissing);
            log::info!(
                "Steam Cloud download for appId {}: not asked ({}); this session runs with cloud off",
                if is_valid_app_id(app_id) {
                    app_id
                } else {
                    "invalid"
                },
                reason.as_str()
            );
            return CloudVerdict::off(reason);
        }
    };
    // A Stop of the appId ends the child at once (the launch is overtaken by the same Stop).
    let cancel = ctx.registry.download_cancel(app_id);
    let mut argv = vec![helper.to_string_lossy().into_owned()];
    argv.extend(["--steam-cloud-sync", app_id, "--wait", SYNC_WAIT_S].map(String::from));
    let out = ctx.helper_run.run_cancellable(argv, SYNC_TIMEOUT, &cancel);
    let verdict = verdict_of(&out);
    match verdict {
        CloudVerdict::Ready { .. } => {
            log::info!("Steam Cloud download for appId {app_id}: finished, cloud is on");
        }
        CloudVerdict::Off {
            reason: reason @ CloudOff::NoAnswer,
            ..
        } => {
            let tail = stderr_tail(&out.stderr);
            log::warn!(
                "Steam Cloud download for appId {app_id}: cloud is off ({}, exit {}){}",
                reason.as_str(),
                exit_word(out.code),
                if tail.is_empty() {
                    String::new()
                } else {
                    format!(" (stderr: {tail})")
                }
            );
        }
        CloudVerdict::Off { reason, .. } => {
            log::info!(
                "Steam Cloud download for appId {app_id}: cloud is off ({})",
                reason.as_str()
            );
        }
    }
    verdict
}

#[cfg(test)]
mod tests;
