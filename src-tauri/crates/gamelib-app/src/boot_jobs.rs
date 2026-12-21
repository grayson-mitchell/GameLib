//! The boot jobs (98.4-04): what the sidecar's boot sequence decided, as pure functions. Pinned to `tests/fixtures/golden/boot_jobs/`,
//! recorded from the real TypeScript, plus the named differences in `boot_jobs/deltas.json`.
//!
//! Every function takes values the shell measured (the platform, a reply, a probe result, a count) and answers a decision or a line;
//! none reads a clock, the network or the disk, and none starts a task. The shell sequences the calls: it waits for the network
//! (bounded by shutdown), fetches, asks and logs. What each part decides:
//!
//! - releases: [`releases_plan`] (skip on Windows, else the URL and its bound), [`split_release_data`] (the wine call's argument and
//!   the anticheat question's hash, or a warning for a document that is not usable), [`anticheat_after_status`] and
//!   [`anticheat_after_download`] (the next step and the warning line).
//! - reconcile: [`reconcile`] (only an answer of exactly `false` removes the stored Epic user).
//! - Rosetta: [`rosetta`] (no prompt, or the prompt's texts and the lines around it).
//! - boot lines: [`boot_facts_line`] and [`asset_root_lines`].
//!
//! A line carries counts, hosts, keys and paths the shell already logs elsewhere; the release document and every reply are never echoed.

use serde_json::{json, Value};

use crate::links::Text;
use crate::{LogLevel, Platform};

/// The release data both consumers read: the wine releases check and the anticheat data check.
pub const RELEASES_URL: &str = "https://raw.githubusercontent.com/Heroic-Games-Launcher/releases-info/refs/heads/main/release-data.json";
/// The bound on the fetch. The TypeScript had none; unbounded boot work is what holds an exiting process open (the Rust shutdown contract).
pub const RELEASES_FETCH_TIMEOUT_MS: u64 = 30_000;

/// The debug line written before the wine releases check.
pub const WINE_READY_LINE: &str = "Releases info ready, checking wine releases";
/// The debug line written before the anticheat data check.
pub const ANTICHEAT_READY_LINE: &str = "Releases info ready, checking anticheat data";

/// What the releases fetch is asked to do.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum ReleasesPlan {
    /// Windows has no wine or anticheat data to refresh.
    Skip,
    Fetch {
        url: &'static str,
        timeout_ms: u64,
    },
}

/// Whether and what to fetch at boot.
pub fn releases_plan(platform: Platform) -> ReleasesPlan {
    match platform {
        Platform::Windows => ReleasesPlan::Skip,
        Platform::Mac | Platform::Linux => ReleasesPlan::Fetch {
            url: RELEASES_URL,
            timeout_ms: RELEASES_FETCH_TIMEOUT_MS,
        },
    }
}

/// The warning for a fetch that failed; `error` is the failure as the log renders it.
pub fn fetch_failed_line(error: &str) -> String {
    format!("Failed download of information about latest releases: {error}")
}

/// The warning for a fetch that could not be started (the online wait refused).
pub fn fetch_not_started_line(error: &str) -> String {
    format!("[bootstrap] fetchLastestReleases() failed: {error}")
}

/// The error line for a wine releases check that failed (logged under the wine downloader's prefix).
pub fn wine_check_failed_line(error: &str) -> String {
    format!("Wine releases check failed {error}")
}

/// What the two consumers of a fetched release document are given.
#[derive(Debug, Clone, PartialEq)]
pub struct ReleaseSplit {
    /// The wine releases check gets the whole document.
    pub wine_args: Value,
    /// The hash the anticheat data check compares with: the Mac or the Linux one, when the document names it.
    pub anticheat_hash: Option<String>,
}

impl ReleaseSplit {
    /// The anticheat status question's argument: `{ latestFileHash }`, or `{}` when the document names no hash.
    pub fn anticheat_status_args(&self) -> Value {
        match &self.anticheat_hash {
            Some(hash) => json!({ "latestFileHash": hash }),
            None => json!({}),
        }
    }
}

/// Splits the document for its two consumers. A document that is not an object with an `anticheatFiles` object is not usable: the
/// answer is a warning line and no consumer is called (T-98.4-10); the document's text is never in the line.
pub fn split_release_data(data: &Value, platform: Platform) -> Result<ReleaseSplit, String> {
    let Some(files) = data.get("anticheatFiles").filter(|files| files.is_object()) else {
        return Err("[bootstrap] release data ignored: it has no anticheatFiles".to_string());
    };
    let key = if platform == Platform::Mac {
        "shaMac"
    } else {
        "shaLinux"
    };
    Ok(ReleaseSplit {
        wine_args: data.clone(),
        anticheat_hash: files.get(key).and_then(Value::as_str).map(str::to_string),
    })
}

/// What follows the anticheat status answer.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum AnticheatStep {
    /// The data file is current.
    Stop,
    /// The file is stale: wait for the network, then ask for the download.
    WaitThenDownload,
    /// The status could not be read: log this warning.
    Warn(String),
}

/// JavaScript's truthiness, for the answers the TypeScript tested with a bare `if`.
fn truthy(value: &Value) -> bool {
    match value {
        Value::Null => false,
        Value::Bool(flag) => *flag,
        Value::Number(number) => number.as_f64().is_some_and(|n| n != 0.0 && !n.is_nan()),
        Value::String(text) => !text.is_empty(),
        Value::Array(_) | Value::Object(_) => true,
    }
}

/// The next step after the status answer. `Err` is the failure as the log renders it.
pub fn anticheat_after_status(reply: &Result<Value, String>) -> AnticheatStep {
    match reply {
        Err(error) => AnticheatStep::Warn(format!("[bootstrap] anticheatStatus failed: {error}")),
        Ok(status) if status.get("needed").is_some_and(truthy) => AnticheatStep::WaitThenDownload,
        Ok(_) => AnticheatStep::Stop,
    }
}

/// The warning after the download answer, if any. The data crate has no logger: a failed fetch or write comes back as a `warning`
/// member beside `written: false`, and a rejected call is a warning of its own. A write that succeeded logs nothing, with or without a
/// warning member.
pub fn anticheat_after_download(reply: &Result<Value, String>) -> Option<String> {
    match reply {
        Err(error) => Some(format!("[bootstrap] anticheatDownload failed: {error}")),
        Ok(result) => {
            if result.get("written").is_some_and(truthy) {
                return None;
            }
            match result.get("warning") {
                Some(Value::String(warning)) if !warning.is_empty() => Some(warning.clone()),
                Some(other) if truthy(other) => Some(other.to_string()),
                _ => None,
            }
        }
    }
}

/// The verbatim line the stored Epic user's removal logs (forced, with no prefix of ours): the line a log search for the removal greps.
pub const USER_NOT_FOUND_LINE: &str = "User Not Found, removing it from Store";

/// What the Epic signed-in answer decides.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Reconcile {
    /// Signed in, or an answer that is not a plain `false`: the stored user stays.
    Keep,
    /// Not signed in: log [`USER_NOT_FOUND_LINE`] (forced) and delete the stored `userInfo`.
    Remove,
    /// The question failed: log this warning and leave the stored user alone.
    Warn(String),
}

/// Only an answer of exactly `false` removes the stored user. A rejection, a malformed answer, `null`, `0`, an empty string, `"false"`
/// or an object keeps it: deleting a signed-in user's account on a transport hiccup is worse than the stale value the lazy read corrects.
pub fn reconcile(reply: &Result<Value, String>) -> Reconcile {
    match reply {
        Err(error) => Reconcile::Warn(reconcile_failed_line(error)),
        Ok(Value::Bool(false)) => Reconcile::Remove,
        Ok(_) => Reconcile::Keep,
    }
}

/// The warning for a failed signed-in check, and for a failed delete of the stored user.
pub fn reconcile_failed_line(error: &str) -> String {
    format!("[bootstrap] reconcileStoreUsersWhenOnline: Epic signed-in check failed: {error}")
}

/// The warning for a reconcile that could not be started (the online wait refused).
pub fn reconcile_not_started_line(error: &str) -> String {
    format!("[bootstrap] reconcileStoreUsersWhenOnline: could not be started: {error}")
}

/// The Rosetta availability probe's program, arguments and bound.
pub const ROSETTA_PROBE_PROGRAM: &str = "arch";
pub const ROSETTA_PROBE_ARGS: [&str; 3] = ["-x86_64", "/usr/sbin/sysctl", "sysctl.proc_translated"];
pub const ROSETTA_PROBE_TIMEOUT_MS: u64 = 10_000;

/// What the Rosetta probe's process answered, when it started at all.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct RosettaProbe {
    pub exit_code: Option<i32>,
    pub timed_out: bool,
}

/// The dialog shown when Rosetta is missing.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct RosettaPrompt {
    pub title: Text,
    pub message: Text,
    /// The one button, typed as is (not translated).
    pub button: &'static str,
    /// The line to log once the dialog was answered.
    pub then_line: &'static str,
}

/// What the probe's answer decides.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct RosettaDecision {
    /// The line to log first.
    pub line: &'static str,
    pub prompt: Option<RosettaPrompt>,
}

/// A probe that did not start (the spawn failed: Rosetta is not installed), timed out or exited non-zero means Rosetta is not available.
pub fn rosetta(probe: &Option<RosettaProbe>) -> RosettaDecision {
    let available = probe.is_some_and(|probe| !probe.timed_out && probe.exit_code == Some(0));
    if available {
        return RosettaDecision {
            line: "Rosetta is available on this system.",
            prompt: None,
        };
    }
    RosettaDecision {
        line: "Rosetta is not available on this system.",
        prompt: Some(RosettaPrompt {
            title: Text::plain("box.warning.rosetta.title", "Rosetta not found"),
            // The default ends in a space, as the TypeScript's did.
            message: Text::plain(
                "box.warning.rosetta.message",
                "GameLib requires Rosetta to run correctly on macOS with Apple Silicon chips. Please install it from the macOS terminal using the following command: \"softwareupdate --install-rosetta\" and restart GameLib. ",
            ),
            button: "OK",
            then_line: "Rosetta is not available, install it with: softwareupdate --install-rosetta from the terminal",
        }),
    }
}

/// The warning for a Rosetta check that failed after it started (the dialog failed, or the texts could not be loaded).
pub fn rosetta_failed_line(error: &str) -> String {
    format!("[bootstrap] checkRosettaInstall() failed: {error}")
}

/// The machine facts the boot line reports.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct BootFacts<'a> {
    /// Node's platform word: `darwin`, `win32` or `linux`.
    pub platform: &'a str,
    /// Node's architecture word: `x64` or `arm64`.
    pub arch: &'a str,
    pub os_release: &'a str,
    /// The first CPU's model, when the system reports a CPU.
    pub cpu_model: Option<&'a str>,
    pub cpu_count: usize,
    pub memory_bytes: u64,
}

/// The one boot line of static machine facts. Memory is rounded to the nearest GiB, halves up.
pub fn boot_facts_line(facts: &BootFacts) -> String {
    let gib = ((facts.memory_bytes as f64) / (1024.0 * 1024.0 * 1024.0) + 0.5).floor() as u64;
    format!(
        "System facts: {} {} {}, CPU: {} x{}, memory: {gib} GiB",
        facts.platform,
        facts.arch,
        facts.os_release,
        facts.cpu_model.unwrap_or("unknown"),
        facts.cpu_count
    )
}

/// The runner binaries the shell expects under `public/bin/<arch>/<platform>/`.
pub const RUNNER_BINARIES: [&str; 4] = ["legendary", "gogdl", "nile", "comet"];

/// What the asset-root check is told.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct AssetRootFacts<'a> {
    pub public_dir: &'a str,
    pub public_dir_exists: bool,
    /// Node's platform and architecture words, which name the binary folders.
    pub platform: &'a str,
    pub arch: &'a str,
}

/// The lines of the asset-root self-check, in order: the public directory, each runner binary (the native-architecture build when it
/// exists, else the x64 one), and an error when anything is missing. `exists` answers whether a path exists. Paths are joined with `/`.
pub fn asset_root_lines(
    facts: &AssetRootFacts,
    exists: &dyn Fn(&str) -> bool,
) -> Vec<(LogLevel, String)> {
    let public_dir = facts.public_dir;
    let mut lines = vec![(
        LogLevel::Info,
        format!(
            "[bootstrap] publicDir resolved={public_dir} exists={}",
            facts.public_dir_exists
        ),
    )];
    let mut missing = !facts.public_dir_exists;
    for name in RUNNER_BINARIES {
        let native = format!("{public_dir}/bin/{}/{}/{name}", facts.arch, facts.platform);
        let fallback = format!("{public_dir}/bin/x64/{}/{name}", facts.platform);
        let resolved = if exists(&native) { native } else { fallback };
        let present = exists(&resolved);
        if !present {
            missing = true;
        }
        lines.push((
            LogLevel::Info,
            format!("[bootstrap] runner binary {name} path={resolved} exists={present}"),
        ));
    }
    if missing {
        lines.push((
            LogLevel::Error,
            format!(
                "[bootstrap] ASSET ROOT DEFECT -- resolved publicDir \"{public_dir}\" is missing required assets; see 34.5-APP-ROOT-SWEEP.md for the full consumer sweep"
            ),
        ));
    }
    lines
}

#[cfg(test)]
mod tests {
    use super::*;

    fn data(files: Value) -> Value {
        json!({ "anticheatFiles": files, "wine": { "x": 1 } })
    }

    #[test]
    fn windows_skips_the_fetch_and_the_others_are_bounded() {
        assert_eq!(releases_plan(Platform::Windows), ReleasesPlan::Skip);
        for platform in [Platform::Mac, Platform::Linux] {
            assert!(matches!(
                releases_plan(platform),
                ReleasesPlan::Fetch { timeout_ms, .. } if timeout_ms > 0
            ));
        }
    }

    #[test]
    fn the_split_picks_the_platforms_hash_and_hands_wine_the_whole_document() {
        let document = data(json!({ "shaMac": "m", "shaLinux": "l" }));
        let mac = split_release_data(&document, Platform::Mac).unwrap();
        assert_eq!(mac.anticheat_hash.as_deref(), Some("m"));
        assert_eq!(mac.wine_args, document);
        let linux = split_release_data(&document, Platform::Linux).unwrap();
        assert_eq!(
            linux.anticheat_status_args(),
            json!({ "latestFileHash": "l" })
        );
        let bare = split_release_data(&data(json!({})), Platform::Linux).unwrap();
        assert_eq!(bare.anticheat_status_args(), json!({}));
    }

    #[test]
    fn a_malformed_document_answers_a_warning_and_never_a_panic() {
        for bad in [
            json!(null),
            json!("text"),
            json!([]),
            json!({}),
            json!({ "anticheatFiles": 7 }),
            json!({ "anticheatFiles": null }),
            json!({ "anticheatFiles": [] }),
        ] {
            let warning = split_release_data(&bad, Platform::Linux).unwrap_err();
            assert!(
                warning.starts_with("[bootstrap] release data ignored"),
                "{warning}"
            );
        }
        // A hash that is not text is no hash.
        let odd = split_release_data(&data(json!({ "shaLinux": 5 })), Platform::Linux).unwrap();
        assert_eq!(odd.anticheat_hash, None);
    }

    #[test]
    fn the_anticheat_steps_follow_the_answers() {
        assert_eq!(
            anticheat_after_status(&Ok(json!({ "needed": true }))),
            AnticheatStep::WaitThenDownload
        );
        assert_eq!(anticheat_after_status(&Ok(json!({}))), AnticheatStep::Stop);
        assert_eq!(
            anticheat_after_status(&Ok(json!({ "needed": 0 }))),
            AnticheatStep::Stop
        );
        assert!(matches!(
            anticheat_after_status(&Err("Error: lost".to_string())),
            AnticheatStep::Warn(line) if line.ends_with("Error: lost")
        ));
        assert_eq!(
            anticheat_after_download(&Ok(json!({ "written": false, "warning": "w" }))).as_deref(),
            Some("w")
        );
        assert_eq!(
            anticheat_after_download(&Ok(json!({ "written": true, "warning": "w" }))),
            None
        );
        assert_eq!(
            anticheat_after_download(&Ok(json!({ "written": false }))),
            None
        );
    }

    #[test]
    fn only_exactly_false_removes_the_stored_user() {
        assert_eq!(reconcile(&Ok(json!(false))), Reconcile::Remove);
        for kept in [
            json!(true),
            json!(null),
            json!(0),
            json!(""),
            json!("false"),
            json!({}),
        ] {
            assert_eq!(reconcile(&Ok(kept)), Reconcile::Keep);
        }
        assert!(matches!(
            reconcile(&Err("Error: x".to_string())),
            Reconcile::Warn(_)
        ));
    }

    #[test]
    fn a_spawn_failure_a_timeout_and_a_non_zero_exit_all_prompt() {
        let ok = RosettaProbe {
            exit_code: Some(0),
            timed_out: false,
        };
        assert!(rosetta(&Some(ok)).prompt.is_none());
        assert!(rosetta(&None).prompt.is_some());
        assert!(rosetta(&Some(RosettaProbe {
            timed_out: true,
            ..ok
        }))
        .prompt
        .is_some());
        assert!(rosetta(&Some(RosettaProbe {
            exit_code: Some(1),
            ..ok
        }))
        .prompt
        .is_some());
        assert!(rosetta(&Some(RosettaProbe {
            exit_code: None,
            ..ok
        }))
        .prompt
        .is_some());
    }

    #[test]
    fn the_boot_line_rounds_memory_to_the_nearest_gib() {
        let facts = BootFacts {
            platform: "linux",
            arch: "x64",
            os_release: "6.1",
            cpu_model: None,
            cpu_count: 0,
            memory_bytes: 429_496_730,
        };
        assert_eq!(
            boot_facts_line(&facts),
            "System facts: linux x64 6.1, CPU: unknown x0, memory: 0 GiB"
        );
    }

    #[test]
    fn a_missing_binary_is_an_error_line_without_the_word_sidecar() {
        let facts = AssetRootFacts {
            public_dir: "/p",
            public_dir_exists: true,
            platform: "linux",
            arch: "x64",
        };
        let lines = asset_root_lines(&facts, &|path: &str| !path.ends_with("comet"));
        let (level, line) = lines.last().unwrap();
        assert_eq!(*level, LogLevel::Error);
        assert!(line.contains("ASSET ROOT DEFECT"));
        assert!(!line.to_lowercase().contains("sidecar"));
        let healthy = asset_root_lines(&facts, &|_: &str| true);
        assert!(healthy.iter().all(|(level, _)| *level == LogLevel::Info));
    }
}
