//! Replays the op cases of `golden/resume` against the owner: the entry, the pushes and the bytes of the
//! files the TS left, for the four writers of the resume group (D-10): `markNativeInstallStarted`
//! (`ResumeOp::MarkStarted`), `clearSteamResumeBreadcrumb` (`Clear`), `markSteamInstallIncomplete`
//! (`MarkIncomplete`), all three written before they return (89 WR-05), and the up-front clear of
//! `resumeInterruptedSteamInstall` (`ClearPending`, pushed and, since quick 261203-chy, written on the
//! coalescing schedule: the named delta `resume--interrupted-clear-pushes-without-persist`).
//!
//! The `init` cases are the boot surface: they scan ACFs, query the sessions and notify, so they belong
//! to the reconcile plan that ports `init()`. They are counted here so a new op kind is not skipped
//! silently.
//!
//! `resumeInterruptedSteamInstall` does more than the clear (it locates the ACF and finalizes through
//! Rust); only the clear writes the library, so only the clear is the owner's. The `wineVersion` store
//! write its bottle-root resolution makes is TS-side and not compared.

mod common;

use std::time::Duration;

use common::*;
use gamelib_core::shutdown::Shutdown;
use gamelib_steamlib::groups::ResumeOp;
use gamelib_steamlib::owner::HostPlatform;
use serde_json::Value;
use tokio::runtime::Handle;

const APP: &str = "1000";
const OPS: [&str; 4] = [
    "markNativeInstallStarted",
    "clearSteamResumeBreadcrumb",
    "markSteamInstallIncomplete",
    "resumeInterruptedSteamInstall",
];

fn op_of(input: &gamelib_store::json::Json) -> ResumeOp {
    match jstr(input, "op") {
        "markNativeInstallStarted" => {
            let crumb = input.get("breadcrumb").expect("breadcrumb");
            ResumeOp::MarkStarted {
                target_steamapps_dir: jstr(crumb, "targetSteamappsDir").to_string(),
                installdir: jstr(crumb, "installdir").to_string(),
                installed_at_start: crumb.get("installedAtStart")
                    == Some(&gamelib_store::json::Json::Bool(true)),
            }
        }
        "clearSteamResumeBreadcrumb" => ResumeOp::Clear,
        "markSteamInstallIncomplete" => ResumeOp::MarkIncomplete,
        "resumeInterruptedSteamInstall" => ResumeOp::ClearPending,
        other => panic!("not a resume op: {other}"),
    }
}

fn is_op_case(case: &gamelib_store::json::Json) -> bool {
    jarr(case, "steps")
        .iter()
        .all(|s| OPS.contains(&jstr(s.get("input").expect("input"), "op")))
}

#[tokio::test]
async fn golden_resume_replays_the_op_cases_entry_pushes_and_bytes() {
    let cases = slice_cases("resume");
    // The two cases the owner deliberately writes where the TS did not (quick 261203-chy): the up-front
    // clear and the boot surface. This test replays the first; the reconcile replays the second.
    let deltas = delta_ids("resume");
    assert_eq!(
        deltas.iter().map(String::as_str).collect::<Vec<_>>(),
        [
            "resume--init-surface-acf-scan-only",
            "resume--interrupted-clear-pushes-without-persist"
        ],
        "the named deltas of golden/resume"
    );
    let (count, floor) = manifest("resume");
    assert_eq!(cases.len() as u64, count, "every recorded case is a file");
    assert!(cases.len() as u64 >= floor);
    let mut compared = 0;
    let mut surface = 0;
    for (id, case) in &cases {
        if !is_op_case(case) {
            assert!(
                jarr(case, "steps")
                    .iter()
                    .all(|s| jstr(s.get("input").unwrap(), "op") == "init"),
                "{id}: a case that is neither a resume op nor the boot surface"
            );
            surface += 1;
            continue;
        }
        let fx = Fixture::new(HostPlatform::Mac);
        let (library, synced_at) = seed_of(case);
        fx.seed(&library, synced_at);
        let owner = fx.open(Handle::current());
        for (n, step) in jarr(case, "steps").iter().enumerate() {
            let input = step.get("input").expect("input");
            let op = op_of(input);
            let immediate = matches!(
                op,
                ResumeOp::MarkStarted { .. } | ResumeOp::Clear | ResumeOp::MarkIncomplete
            );
            let (rev_before, writes_before) = (owner.rev(), owner.persist_writes());
            let reply = owner.resume(jstr(input, "appId"), op);
            let golden_sha = step.get("fileSha256").expect("fileSha256");
            let recorded_lib = jopt_str(golden_sha, "steam_library").map(str::to_string);
            // A named delta writes what it pushed: the recorded file with the seed's game replaced by the
            // recorded `entryAfter`. Every other case has the recorded bytes.
            let want_lib = if deltas.contains(id.as_str()) {
                assert_eq!(jarr(case, "steps").len(), 1, "{id}: a one-step delta");
                let games: Vec<gamelib_store::json::Json> = library
                    .iter()
                    .map(|g| match step.get("entryAfter") {
                        Some(after)
                            if after != &gamelib_store::json::Json::Null
                                && g.get("app_name") == after.get("app_name") =>
                        {
                            after.clone()
                        }
                        _ => g.clone(),
                    })
                    .collect();
                let built = Some(sha256_hex(&library_text_after(step, &games)));
                assert_ne!(
                    built, recorded_lib,
                    "{id}: a delta differs from the recording"
                );
                built
            } else {
                recorded_lib
            };

            if immediate && reply.rev != rev_before {
                // The change is on disk before the op returns, with nothing flushed.
                assert_eq!(
                    owner.persist_writes(),
                    writes_before + 1,
                    "{id}: step {n}: written before the op returned"
                );
                assert!(!owner.is_dirty(), "{id}");
                assert_eq!(
                    fx.file_text("steam_library").map(|t| sha256_hex(&t)),
                    want_lib,
                    "{id}: step {n}: bytes right after an Immediate op"
                );
            } else if immediate {
                assert_eq!(
                    owner.persist_writes(),
                    writes_before,
                    "{id}: step {n}: a no-op writes nothing"
                );
            }
            assert!(
                owner.flush(Duration::from_secs(10)),
                "{id}: step {n}: flush"
            );

            let want_after = match step.get("entryAfter").expect("entryAfter") {
                gamelib_store::json::Json::Null => None,
                other => Some(other.clone()),
            };
            assert_eq!(owner.get(APP), want_after, "{id}: step {n}: entry");

            // The TS emits only the entry for these ops (the resume-interrupted op goes on to the
            // finalize, whose pushes are not the owner's: the golden shows one push, the clear's).
            let want_emits: Vec<(String, Vec<Value>)> = jarr(step, "emits")
                .iter()
                .map(|e| {
                    (
                        jstr(e, "channel").to_string(),
                        jarr(e, "args").iter().map(|a| a.to_value()).collect(),
                    )
                })
                .collect();
            assert_eq!(
                fx.recording.take_emits(),
                want_emits,
                "{id}: step {n}: pushes"
            );

            for (name, want) in [
                ("steam_library", want_lib.clone()),
                (
                    "steam_sync",
                    jopt_str(golden_sha, "steam_sync").map(str::to_string),
                ),
            ] {
                assert_eq!(
                    fx.file_text(name).map(|t| sha256_hex(&t)),
                    want,
                    "{id}: step {n}: bytes of {name}"
                );
            }
        }
        compared += 1;
    }
    assert_eq!(
        surface, 4,
        "the four boot-surface cases are the reconcile plan's"
    );
    assert!(compared >= 10, "the ten op cases were replayed");
    report(&format!(
        "golden resume: compared {compared} (the {surface} init cases belong to the reconcile plan)"
    ));
}

/// RESEARCH Pitfall 5 (260821-rb5): a hard kill right after the breadcrumb start leaves partial bytes on
/// disk and no ACF, so the breadcrumb in `steam_library.json` is the only record. It must be there with
/// the coalescer never having run: the owner is dropped without a flush.
#[tokio::test]
async fn a_kill_after_mark_started_still_finds_the_breadcrumb_on_disk() {
    let fx = Fixture::new(HostPlatform::Mac);
    fx.seed(&[game(APP)], Some(PINNED_NOW_MS));
    let shutdown = Shutdown::new();
    let owner = fx.open_with_shutdown(Handle::current(), shutdown);
    owner.resume(
        APP,
        ResumeOp::MarkStarted {
            target_steamapps_dir: "/fake/steam/steamapps".to_string(),
            installdir: "TestGame".to_string(),
            installed_at_start: false,
        },
    );
    // Nothing awaited since the op: the coalescer task has not had a turn on this single-threaded
    // runtime, and the owner is dropped with no flush.
    assert!(!owner.is_dirty(), "an Immediate op leaves nothing pending");
    drop(owner);

    let text = fx.file_text("steam_library").expect("steam_library.json");
    let file = parse_text(&text);
    let games = jarr(&file, "games");
    let install = games[0].get("install").expect("install");
    assert_eq!(
        install.get("steamResumePending"),
        Some(&gamelib_store::json::Json::Bool(true)),
        "the breadcrumb survived without a flush"
    );
    assert_eq!(
        jstr(install, "steamResumeTargetSteamappsDir"),
        "/fake/steam/steamapps"
    );
    assert_eq!(jstr(install, "steamResumeInstalldir"), "TestGame");
}

/// An entry as the library holds it while a cancel is on its way: installed, with an install object.
fn seeded(install: &str) -> gamelib_store::json::Json {
    parse_text(&format!(
        r#"{{"runner":"steam","app_name":"{APP}","title":"Test Game","art_cover":"","art_square":"","is_installed":true,"install":{install},"canRunOffline":false}}"#
    ))
}

/// The one entry of the `steam_library.json` on disk.
fn entry_on_disk(fx: &Fixture) -> gamelib_store::json::Json {
    let text = fx.file_text("steam_library").expect("steam_library.json");
    jarr(&parse_text(&text), "games")[0].clone()
}

/// 89 WR-05: a restart in the middle of a cancel must not read a stale installed flag. The mark is on
/// disk with the coalescer never having run: the owner is dropped without a flush.
#[tokio::test]
async fn a_kill_after_mark_incomplete_does_not_leave_the_entry_installed_on_disk() {
    let fx = Fixture::new(HostPlatform::Mac);
    fx.seed(
        &[seeded(
            r#"{"install_path":"/fake/steam/steamapps/common/TestGame"}"#,
        )],
        Some(PINNED_NOW_MS),
    );
    let owner = fx.open_with_shutdown(Handle::current(), Shutdown::new());
    owner.resume(APP, ResumeOp::MarkIncomplete);
    assert!(!owner.is_dirty(), "an Immediate op leaves nothing pending");
    drop(owner);

    let entry = entry_on_disk(&fx);
    assert_eq!(
        entry.get("is_installed"),
        Some(&gamelib_store::json::Json::Bool(false))
    );
    assert_eq!(
        entry
            .get("install")
            .and_then(|i| i.get("steamResumePending")),
        Some(&gamelib_store::json::Json::Bool(true))
    );
}

/// 89 WR-05: the cleared breadcrumb is on disk before the op returns, so a kill cannot bring it back.
#[tokio::test]
async fn a_kill_after_clear_does_not_bring_the_breadcrumb_back() {
    let fx = Fixture::new(HostPlatform::Mac);
    fx.seed(
        &[seeded(
            r#"{"steamResumePending":true,"steamResumeTargetSteamappsDir":"/fake/steam/steamapps","steamResumeInstalldir":"TestGame","steamResumeInstalledAtStart":true}"#,
        )],
        Some(PINNED_NOW_MS),
    );
    let owner = fx.open_with_shutdown(Handle::current(), Shutdown::new());
    owner.resume(APP, ResumeOp::Clear);
    assert!(!owner.is_dirty(), "an Immediate op leaves nothing pending");
    drop(owner);

    let entry = entry_on_disk(&fx);
    let install = entry.get("install").expect("install");
    assert_eq!(
        install.get("steamResumePending"),
        Some(&gamelib_store::json::Json::Bool(false))
    );
    for key in [
        "steamResumeTargetSteamappsDir",
        "steamResumeInstalldir",
        "steamResumeInstalledAtStart",
    ] {
        assert_eq!(install.get(key), None, "{key} is gone");
    }
}

/// The boot surface and the up-front clear stay on the coalescing schedule.
#[tokio::test]
async fn surface_and_clear_pending_still_join_the_coalescing_window() {
    for op in [ResumeOp::Surface, ResumeOp::ClearPending] {
        let fx = Fixture::new(HostPlatform::Mac);
        fx.seed(
            &[seeded(r#"{"steamResumePending":true}"#)],
            Some(PINNED_NOW_MS),
        );
        let owner = fx.open_with_shutdown(Handle::current(), Shutdown::new());
        owner.resume(APP, op.clone());
        assert!(owner.is_dirty(), "{op:?} leaves the write pending");
        assert_eq!(owner.persist_writes(), 0, "{op:?} wrote before returning");
        assert!(owner.flush(Duration::from_secs(10)), "{op:?}: flush");
    }
}

#[tokio::test]
async fn breadcrumb_app_ids_lists_entries_carrying_both_breadcrumb_keys_in_library_order() {
    let fx = Fixture::new(HostPlatform::Mac);
    fx.seed(
        &[game("3000"), game("1000"), game("2000")],
        Some(PINNED_NOW_MS),
    );
    let owner = fx.open(Handle::current());
    assert!(owner.breadcrumb_app_ids().is_empty());
    for app in ["2000", "3000"] {
        owner.resume(
            app,
            ResumeOp::MarkStarted {
                target_steamapps_dir: "/fake/steamapps".to_string(),
                installdir: format!("Dir{app}"),
                installed_at_start: false,
            },
        );
    }
    // A pending marker alone is not a breadcrumb (`markSteamInstallIncomplete` sets only that).
    owner.resume("1000", ResumeOp::MarkIncomplete);
    assert_eq!(owner.breadcrumb_app_ids(), ["3000", "2000"]);
    // Clearing drops the keys the read looks for.
    owner.resume("3000", ResumeOp::Clear);
    assert_eq!(owner.breadcrumb_app_ids(), ["2000"]);
}

#[tokio::test]
async fn a_resume_op_on_an_app_the_library_does_not_hold_changes_nothing() {
    let fx = Fixture::new(HostPlatform::Mac);
    fx.seed(&[game("1000")], Some(PINNED_NOW_MS));
    let owner = fx.open(Handle::current());
    let rev = owner.rev();
    for op in [
        ResumeOp::MarkStarted {
            target_steamapps_dir: "/d".to_string(),
            installdir: "x".to_string(),
            installed_at_start: true,
        },
        ResumeOp::Clear,
        ResumeOp::MarkIncomplete,
        ResumeOp::ClearPending,
    ] {
        let reply = owner.resume("999", op);
        assert_eq!(reply.entry, None, "never fabricated");
        assert_eq!(reply.rev, rev);
    }
    assert_eq!(owner.persist_writes(), 0);
    assert!(fx.recording.take_emits().is_empty());
}

#[tokio::test]
async fn clear_and_clear_pending_are_no_ops_when_there_is_nothing_to_clear() {
    let fx = Fixture::new(HostPlatform::Mac);
    fx.seed(&[game("1000")], Some(PINNED_NOW_MS));
    let owner = fx.open(Handle::current());
    let rev = owner.rev();
    for op in [ResumeOp::Clear, ResumeOp::ClearPending] {
        let reply = owner.resume("1000", op);
        assert_eq!(reply.entry, owner.get("1000"), "the entry as it is");
        assert_eq!(reply.rev, rev, "no change, no rev");
    }
    assert!(!owner.is_dirty());
    assert!(fx.recording.take_emits().is_empty(), "nothing is pushed");
}
