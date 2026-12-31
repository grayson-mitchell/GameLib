//! The one run of `--steam-cloud-sync` over a scripted [`HelperRun`]: what is run, and which answers are ready.

use std::sync::{Arc, Mutex};
use std::time::Duration;

use gamelib_steaminstall::ports::{HelperOutput, HelperRun};

use super::*;
use crate::helper::test_ports::{helper_ctx, ScriptedSpawner};

const APP: &str = "206060";

/// Answers every run with one output and records what was run.
struct OneReply {
    reply: HelperOutput,
    runs: Mutex<Vec<(Vec<String>, Duration)>>,
}

impl HelperRun for OneReply {
    fn run(&self, argv: Vec<String>, timeout: Duration) -> HelperOutput {
        self.runs.lock().expect("runs").push((argv, timeout));
        self.reply.clone()
    }
}

fn exited(code: i32, stdout: &str) -> HelperOutput {
    HelperOutput {
        stdout: stdout.to_string(),
        stderr: String::new(),
        code: Some(code),
    }
}

fn line(ready: u8, reason: &str, has_cloud: u8) -> String {
    format!(
        "{{\"result\":\"ok\",\"ready\":{ready},\"reason\":\"{reason}\",\"hasCloud\":{has_cloud},\"state\":2,\"waitMs\":12}}\n"
    )
}

fn ctx_with(reply: HelperOutput) -> (HelperCtx, Arc<OneReply>) {
    let run = Arc::new(OneReply {
        reply,
        runs: Mutex::new(Vec::new()),
    });
    let mut ctx = helper_ctx(ScriptedSpawner::new(), std::path::Path::new("/unused"));
    ctx.helper_run = run.clone();
    (ctx, run)
}

fn verdict(reply: HelperOutput) -> CloudVerdict {
    sync_before_launch(&ctx_with(reply).0, APP, false)
}

fn off(reason: CloudOff, has_cloud: HasCloud) -> CloudVerdict {
    CloudVerdict::Off { reason, has_cloud }
}

#[test]
fn a_ready_line_from_a_run_that_exited_zero_is_ready() {
    let (ctx, run) = ctx_with(exited(0, &line(1, "synced", 1)));
    assert_eq!(
        sync_before_launch(&ctx, APP, false),
        CloudVerdict::Ready {
            has_cloud: HasCloud::Yes
        }
    );
    let runs = run.runs.lock().expect("runs");
    assert_eq!(runs.len(), 1);
    assert_eq!(
        runs[0].0[1..],
        ["--steam-cloud-sync", APP, "--wait", "30"].map(String::from)
    );
    assert_eq!(runs[0].1, Duration::from_millis(45_000));
    drop(runs);
    // Steam's own noise before the one result line does not matter.
    assert_eq!(
        verdict(exited(
            0,
            &format!("Steam noise\n{}\n", line(1, "synced", 0))
        )),
        CloudVerdict::Ready {
            has_cloud: HasCloud::No
        }
    );
}

#[test]
fn each_reason_the_helper_names_is_off_with_what_the_game_has() {
    for (word, reason) in [
        ("cloud-disabled", CloudOff::CloudDisabled),
        ("conflict", CloudOff::Conflict),
        ("not-synced", CloudOff::NotSynced),
        ("refused", CloudOff::Refused),
        ("timeout", CloudOff::Timeout),
    ] {
        assert_eq!(
            verdict(exited(0, &line(0, word, 1))),
            off(reason, HasCloud::Yes),
            "{word}"
        );
        assert_eq!(
            verdict(exited(0, &line(0, word, 0))),
            off(reason, HasCloud::No),
            "{word}"
        );
    }
    assert_eq!(
        verdict(exited(
            2,
            "{\"result\":\"unavailable\",\"reason\":\"no-steam\"}\n"
        )),
        off(CloudOff::Unavailable, HasCloud::Unknown)
    );
}

#[test]
fn any_doubt_about_the_answer_is_off() {
    let ready = line(1, "synced", 1);
    // A run that did not exit: a spawn failure, a kill or the outer bound, whatever it had printed.
    let killed = HelperOutput {
        stdout: ready.clone(),
        stderr: String::new(),
        code: None,
    };
    assert_eq!(verdict(killed), off(CloudOff::NoAnswer, HasCloud::Unknown));
    assert_eq!(
        verdict(HelperOutput::default()),
        off(CloudOff::NoAnswer, HasCloud::Unknown)
    );
    for (code, stdout) in [
        (1, ready.clone()),
        (64, "{\"result\":\"usage\",\"error\":\"bad\"}\n".to_string()),
        (0, String::new()),
        (0, "ready\n".to_string()),
        (0, "[1]\n".to_string()),
        (0, "{\"ready\":1,\"reason\":\"synced\"}\n".to_string()),
        (0, format!("{ready}trailing noise\n")),
    ] {
        assert_eq!(
            verdict(exited(code, &stdout)),
            off(CloudOff::NoAnswer, HasCloud::Unknown),
            "exit {code}: {stdout}"
        );
    }
    // A result line that says ok and is wrong about the rest keeps only what it says the game has.
    for stdout in [
        "{\"result\":\"ok\",\"hasCloud\":1}\n",
        "{\"result\":\"ok\",\"ready\":\"1\",\"reason\":\"synced\",\"hasCloud\":1}\n",
        "{\"result\":\"ok\",\"ready\":true,\"reason\":\"synced\",\"hasCloud\":1}\n",
        "{\"result\":\"ok\",\"ready\":1,\"reason\":\"conflict\",\"hasCloud\":1}\n",
        "{\"result\":\"ok\",\"ready\":1,\"hasCloud\":1}\n",
        "{\"result\":\"ok\",\"ready\":0,\"reason\":\"a-new-word\",\"hasCloud\":1}\n",
    ] {
        assert_eq!(
            verdict(exited(0, stdout)),
            off(CloudOff::NoAnswer, HasCloud::Yes),
            "{stdout}"
        );
    }
}

#[test]
fn offline_off_macos_no_helper_and_a_bad_app_id_run_nothing() {
    let ready = exited(0, &line(1, "synced", 1));
    let (ctx, run) = ctx_with(ready.clone());
    assert_eq!(
        sync_before_launch(&ctx, APP, true),
        off(CloudOff::Offline, HasCloud::Unknown)
    );
    assert_eq!(
        sync_before_launch(&ctx, "1 --wait", false),
        off(CloudOff::NoAnswer, HasCloud::Unknown)
    );
    let mut linux = ctx.clone();
    linux.platform = "linux";
    assert_eq!(
        sync_before_launch(&linux, APP, false),
        off(CloudOff::NotMacos, HasCloud::Unknown)
    );
    let mut bare = ctx.clone();
    bare.helper_path = None;
    assert_eq!(
        sync_before_launch(&bare, APP, false),
        off(CloudOff::HelperMissing, HasCloud::Unknown)
    );
    assert!(run.runs.lock().expect("runs").is_empty());
}

#[test]
fn who_is_told_follows_whether_the_game_has_cloud_saves() {
    for reason in [
        CloudOff::Conflict,
        CloudOff::NotSynced,
        CloudOff::Refused,
        CloudOff::Timeout,
        CloudOff::Unavailable,
        CloudOff::NoAnswer,
        CloudOff::Offline,
        CloudOff::HelperMissing,
        CloudOff::IdentityOnly,
    ] {
        assert_eq!(off(reason, HasCloud::Yes).to_tell(), Some(reason));
        assert_eq!(off(reason, HasCloud::No).to_tell(), None);
        let failed_to_run = matches!(
            reason,
            CloudOff::Unavailable | CloudOff::NoAnswer | CloudOff::HelperMissing
        );
        assert_eq!(
            off(reason, HasCloud::Unknown).to_tell(),
            failed_to_run.then_some(reason),
            "{reason:?}"
        );
    }
    assert_eq!(off(CloudOff::CloudDisabled, HasCloud::Yes).to_tell(), None);
    assert_eq!(
        CloudVerdict::Ready {
            has_cloud: HasCloud::Yes
        }
        .to_tell(),
        None
    );
    assert_eq!(CloudVerdict::NOT_ASKED.to_tell(), None);
}

#[test]
fn the_identity_only_verdict_is_never_ready() {
    assert_eq!(
        CloudVerdict::Ready {
            has_cloud: HasCloud::Yes
        }
        .identity_only(),
        off(CloudOff::IdentityOnly, HasCloud::Yes)
    );
    for kept in [
        off(CloudOff::Conflict, HasCloud::Yes),
        off(CloudOff::CloudDisabled, HasCloud::Yes),
        off(CloudOff::Unavailable, HasCloud::Unknown),
    ] {
        assert_eq!(kept.identity_only(), kept);
    }
    assert_eq!(
        off(CloudOff::Timeout, HasCloud::No).identity_only(),
        off(CloudOff::IdentityOnly, HasCloud::No)
    );
}
