---
phase: quick-261228-8i2
verified: 2026-12-27T23:04:07Z
status: human_needed
score: 26/26 must-haves verified
covered_files:
  - ".planning/quick/261228-8i2-failed-installs-and-updates-never-record/261228-8i2-01-PLAN.md"
  - ".planning/quick/261228-8i2-failed-installs-and-updates-never-record/261228-8i2-01-SUMMARY.md"
  - ".planning/quick/261228-8i2-failed-installs-and-updates-never-record/261228-8i2-02-PLAN.md"
  - ".planning/quick/261228-8i2-failed-installs-and-updates-never-record/261228-8i2-02-SUMMARY.md"
  - ".planning/quick/261228-8i2-failed-installs-and-updates-never-record/261228-8i2-03-PLAN.md"
  - ".planning/quick/261228-8i2-failed-installs-and-updates-never-record/261228-8i2-03-SUMMARY.md"
  - ".planning/quick/261228-8i2-failed-installs-and-updates-never-record/261228-8i2-04-PLAN.md"
  - ".planning/quick/261228-8i2-failed-installs-and-updates-never-record/261228-8i2-04-SUMMARY.md"
  - "meta/i18nCatalogPresenceBaseline.json"
  - "public/locales/en/gamelib.json"
  - "src-tauri/Cargo.lock"
  - "src-tauri/crates/README.md"
  - "src-tauri/crates/gamelib-app/Cargo.toml"
  - "src-tauri/crates/gamelib-app/src/repair.rs"
  - "src-tauri/crates/gamelib-core/src/helper_output.rs"
  - "src-tauri/crates/gamelib-core/src/lib.rs"
  - "src-tauri/crates/gamelib-downloads/src/actor.rs"
  - "src-tauri/crates/gamelib-downloads/src/element.rs"
  - "src-tauri/crates/gamelib-downloads/src/notify.rs"
  - "src-tauri/crates/gamelib-downloads/src/ports.rs"
  - "src-tauri/crates/gamelib-downloads/tests/common/fakes.rs"
  - "src-tauri/crates/gamelib-downloads/tests/regressions.rs"
  - "src-tauri/crates/gamelib-gog/src/bin/gogdl_stub.rs"
  - "src-tauri/crates/gamelib-gog/src/game/install.rs"
  - "src-tauri/crates/gamelib-gog/src/game/mod.rs"
  - "src-tauri/crates/gamelib-gog/src/game/proof.rs"
  - "src-tauri/crates/gamelib-gog/src/game/update.rs"
  - "src-tauri/crates/gamelib-gog/src/runner.rs"
  - "src-tauri/crates/gamelib-gog/tests/fixtures/golden/install/deltas.json"
  - "src-tauri/crates/gamelib-gog/tests/golden_install.rs"
  - "src-tauri/crates/gamelib-gog/tests/install_stub.rs"
  - "src-tauri/crates/gamelib-launch/src/runner/mod.rs"
  - "src-tauri/crates/gamelib-launch/src/runner/watched.rs"
  - "src-tauri/crates/gamelib-legendary/src/bin/legendary_stub.rs"
  - "src-tauri/crates/gamelib-legendary/src/disk/installed.rs"
  - "src-tauri/crates/gamelib-legendary/src/disk/mod.rs"
  - "src-tauri/crates/gamelib-legendary/src/disk/resume.rs"
  - "src-tauri/crates/gamelib-legendary/src/game/install.rs"
  - "src-tauri/crates/gamelib-legendary/src/game/mod.rs"
  - "src-tauri/crates/gamelib-legendary/src/game/repair.rs"
  - "src-tauri/crates/gamelib-legendary/src/game/save_path.rs"
  - "src-tauri/crates/gamelib-legendary/src/game/update.rs"
  - "src-tauri/crates/gamelib-legendary/tests/flows_stub.rs"
  - "src-tauri/crates/gamelib-nile/Cargo.toml"
  - "src-tauri/crates/gamelib-nile/src/bin/nile_stub.rs"
  - "src-tauri/crates/gamelib-nile/src/command.rs"
  - "src-tauri/crates/gamelib-nile/src/ctx.rs"
  - "src-tauri/crates/gamelib-nile/src/game/before.rs"
  - "src-tauri/crates/gamelib-nile/src/game/files.rs"
  - "src-tauri/crates/gamelib-nile/src/game/install.rs"
  - "src-tauri/crates/gamelib-nile/src/game/mod.rs"
  - "src-tauri/crates/gamelib-nile/src/lib.rs"
  - "src-tauri/crates/gamelib-nile/src/manifest.rs"
  - "src-tauri/crates/gamelib-nile/tests/fixtures/golden/install/deltas.json"
  - "src-tauri/crates/gamelib-nile/tests/golden_argv.rs"
  - "src-tauri/crates/gamelib-nile/tests/golden_install.rs"
  - "src-tauri/crates/gamelib-nile/tests/golden_runner.rs"
  - "src-tauri/crates/gamelib-nile/tests/install_stub.rs"
  - "src-tauri/crates/gamelib-steambridge/src/maintenance/verify.rs"
  - "src-tauri/crates/gamelib-steambridge/src/orchestrate/maintenance.rs"
  - "src-tauri/src/downloads_runners.rs"
  - "src-tauri/src/downloads_runners/post_run.rs"
  - "src-tauri/src/downloads_steam.rs"
  - "src/common/types.ts"
  - "src/frontend/components/UI/ActionOutcomeNotice/__tests__/ActionOutcomeNotice.test.tsx"
  - "src/frontend/components/UI/ActionOutcomeNotice/index.tsx"
  - "src/frontend/screens/DownloadManager/components/DownloadManagerItem/__tests__/unconfirmedRow.test.tsx"
  - "src/frontend/screens/DownloadManager/components/DownloadManagerItem/index.tsx"
covered_digest: "v4:sha256:902c6ef23e34e69baaf4c6b2dcba3264b187097ef1f045db5be54cc391a3533a"
behavior_unverified: 0
overrides_applied: 0
human_verification:
  - test: "Fill a small disk during an Epic, a GOG and an Amazon install (macOS; Epic and Amazon also on Windows; GOG also on Linux), then free space and install again. Steps are in 261228-8i2-04-SUMMARY.md, 'Live checks for the operator'."
    expected: "The notification says the installation failed because the disk is full, the game shows as not installed, its files stay, the retry ends as installed and Verify finds nothing. On Windows no uninstaller or permission prompt appears."
    why_human: "Only stand-in helpers have run. No real helper has filled a real disk, so the lines it prints and what it leaves behind are read from source."
  - test: "Fill the disk during an update (Epic, GOG, Amazon, whichever has one on offer), then free space and update again. For Amazon, edit a settings file before an update."
    expected: "'Update failed: the disk is full', the old version stays and the update is still offered, the retry works and the game starts. The edited settings file does not fail the update."
    why_human: "Real helpers, real stores and a real disk."
  - test: "Amazon Verify on a good game, then after changing one byte of a large file."
    expected: "All files verified, then 'Repaired 1 damaged file', with the same version shown as before."
    why_human: "Needs a real nile verify against Amazon."
  - test: "Steam bridge Verify of a game with a depot the account cannot read, if one is at hand."
    expected: "Only part of the game could be checked, in the notification and in the app."
    why_human: "Needs a real bottle and account. Leave to the tests if no such game exists."
  - test: "Cancel, pause and resume, and quit mid-install, for each of the three stores."
    expected: "As before: no failure is reported and the download carries on."
    why_human: "Real process behaviour of the helpers."
---

# Quick 261228-8i2 Verification Report

**Goal:** A failed Epic, GOG or Amazon install or update is never recorded or shown as finished; a full disk is named when it is the
cause; an exit 0 that nothing confirms is kept with a "couldn't confirm, use Verify" warning; Amazon installs, updates and Verify
compare files with the manifest; a Steam bridge Verify that skipped a depot says it was only partly checked.

**Status:** human_needed. No gaps found. What is left is the live checks the SUMMARYs already list.
**Re-verification:** No.

## Observable Truths

| Plan | Must-haves | Status | Evidence |
| ---- | ---------- | ------ | -------- |
| 01 (GOG, shared table, Downloads) | 6/6 | VERIFIED | `gog/game/install.rs` and `update.rs` read the live stream (`WatchedSink`) after the abort and before anything is recorded; `proof.rs` takes a manifest rewritten during the run; `notify.rs` picks the disk-full and unconfirmed texts; `actor.rs` sets `unconfirmed` only on a done run and strips it in `add`. Lines checked against gogdl 1.3.0. Tests: `gog install_stub` 9, `golden_install` 22, `downloads regressions` 103, `core helper_output` 9, `golden_repair` 4. |
| 02 (Epic) | 6/6 | VERIFIED | `legendary/game/install.rs` and `update.rs` call `InstalledBefore::put_back` on every failure ending, after the abort check; a restored entry carries `needs_verification` and the next update passes `--repair-and-update`; `repair.rs` removes the leftover list before a Verify only. Lines and exit-0 paths checked against legendary 0.21.0; legendary does not block a launch on the mark. Tests: `flows_stub` 28. |
| 03 (Amazon) | 9/9 | VERIFIED | `nile/game/install.rs` `verdict`, `files.rs`, `before.rs`, `manifest.rs`; checked against nile 1.2.0 (`manager.py`, `worker.py`, `cli.py`, `config.py`). `nile_stop` reaches `stop_verify`. Tests: `install_stub` 36, goldens 12. |
| 04 (Verify answers, row, texts) | 5/5 | VERIFIED | `app/repair.rs` (`PartlyChecked`, `FileCheck`), `steambridge` `partial`, `ActionOutcomeNotice`, `DownloadManagerItem`, eight keys in `en/gamelib.json`. Tests: app `repair` 17, steambridge verify 45, jest 25. |

**Score:** 26/26 (0 behavior-unverified).

That the tests would fail without the code was judged by reading their assertions. No source was changed, so nothing was mutated.

## Review fixes (c77d8cfca8)

- CR-01: `nile update` gets `--path <recorded folder>`. nile 1.2.0 accepts it for `update` (`dest=exact_path`). A gone folder runs
  nothing, and a run that recorded another folder is a failed update. Covered by `an_update_names_the_folder_of_the_game`,
  `..._in_another_folder_or_nowhere_...` and `..._folder_is_gone_runs_nothing`.
- WR-01: no readable record after a run is a failure and the records are put back. Covered by
  `an_install_that_left_no_readable_record_is_a_failed_install`.

## Behavioral Spot-Checks

`pnpm codecheck` passed (no output). `pnpm lint-translations:gamelib`: 0 hard failures. The test targets above all passed. The full
Rust suite was running elsewhere and its result was not seen. No probes apply.

## Anti-Patterns

None. The added lines of the diff under `src-tauri`, `src`, `meta` and `public` hold no TBD, FIXME, XXX, TODO or HACK.

## Residual limits (not gaps; developer's call)

- **Epic DLC inside an update** (`gamelib-legendary/src/game/update.rs:128-137`): `put_back` restores only the game's record. A DLC
  that legendary recorded during a failed update keeps its new version. Plan 02 lists this as a known limit, and the todo
  `2026-12-28-epic-update-installs-every-owned-dlc.md` covers the DLC part of updates. CONTEXT.md does not mention it.
- **Amazon update, same-size file** (`gamelib-nile/src/game/files.rs:61-84`): sizes and the `.patch` leftover are compared, not
  contents. A changed file of the same size whose download never created its `.patch` would pass. Inferred from `worker.py`; narrow.
- **GOG redistributables update** (`gamelib-gog/src/redist.rs:350-376`): a failure is still detected, but no cause is named. That
  entry sends no notification.
- Outside the three stores (`gamelib-steambridge/src/orchestrate/maintenance.rs:233-238`): a Steam install or update that joined a
  partly checked Verify is answered `done`, as before.

## Not checked

Windows and Linux builds (the new `GetDiskFreeSpaceExW` and `statvfs` calls), the full Rust suite, and every live behaviour above.

---

_Verifier: Claude (gsd-verifier)_
