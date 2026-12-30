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

fn off(reason: CloudOff, has_cloud: bool) -> CloudVerdict {
    CloudVerdict::Off { reason, has_cloud }
}

#[test]
fn a_ready_line_from_a_run_that_exited_zero_is_ready() {
    let (ctx, run) = ctx_with(exited(0, &line(1, "synced", 1)));
    assert_eq!(
        sync_before_launch(&ctx, APP, false),
        CloudVerdict::Ready { has_cloud: true }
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
        CloudVerdict::Ready { has_cloud: false }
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
            off(reason, true),
            "{word}"
        );
        assert_eq!(
            verdict(exited(0, &line(0, word, 0))),
            off(reason, false),
            "{word}"
        );
    }
    assert_eq!(
        verdict(exited(
            2,
            "{\"result\":\"unavailable\",\"reason\":\"no-steam\"}\n"
        )),
        off(CloudOff::Unavailable, false)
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
    assert_eq!(verdict(killed), off(CloudOff::NoAnswer, false));
    assert_eq!(
        verdict(HelperOutput::default()),
        off(CloudOff::NoAnswer, false)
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
            off(CloudOff::NoAnswer, false),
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
            off(CloudOff::NoAnswer, true),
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
        off(CloudOff::Offline, false)
    );
    assert_eq!(
        sync_before_launch(&ctx, "1 --wait", false),
        off(CloudOff::NoAnswer, false)
    );
    let mut linux = ctx.clone();
    linux.platform = "linux";
    assert_eq!(
        sync_before_launch(&linux, APP, false),
        off(CloudOff::NotMacos, false)
    );
    let mut bare = ctx.clone();
    bare.helper_path = None;
    assert_eq!(
        sync_before_launch(&bare, APP, false),
        off(CloudOff::HelperMissing, false)
    );
    assert!(run.runs.lock().expect("runs").is_empty());
}

#[test]
fn only_a_game_with_cloud_saves_is_told_about_and_never_for_the_users_own_switch() {
    for reason in [
        CloudOff::Conflict,
        CloudOff::NotSynced,
        CloudOff::Refused,
        CloudOff::Timeout,
        CloudOff::Unavailable,
        CloudOff::NoAnswer,
        CloudOff::IdentityOnly,
    ] {
        assert_eq!(off(reason, true).to_tell(), Some(reason));
        assert_eq!(off(reason, false).to_tell(), None);
    }
    assert_eq!(off(CloudOff::CloudDisabled, true).to_tell(), None);
    assert_eq!(CloudVerdict::Ready { has_cloud: true }.to_tell(), None);
    assert_eq!(CloudVerdict::NOT_ASKED.to_tell(), None);
}

#[test]
fn the_identity_only_verdict_is_never_ready() {
    assert_eq!(
        CloudVerdict::Ready { has_cloud: true }.identity_only(),
        off(CloudOff::IdentityOnly, true)
    );
    assert_eq!(
        off(CloudOff::Conflict, true).identity_only(),
        off(CloudOff::Conflict, true)
    );
    assert_eq!(
        off(CloudOff::CloudDisabled, true).identity_only(),
        off(CloudOff::CloudDisabled, true)
    );
    assert_eq!(
        off(CloudOff::Timeout, false).identity_only(),
        off(CloudOff::IdentityOnly, false)
    );
}
