---
status: resolved
trigger: "G-93-1"
created: 2026-12-18
updated: 2026-12-18
---

# Debug: G-93-1 resumed GOG download displays 0%

## Symptoms

DATA_START
- expected: A resumed GOG download displays progress against the whole game, so it reopens near where it stopped. A small dip (partly written files downloaded again) is accepted by the user; a drop to 0% is not.
- actual: The resumed download displays 0%. User: "fail, started from 0"; after stopping and installing again: "installing again 'seems' to start at 0 again".
- errors: none
- timeline: Found in Phase 93 UAT test 1, 2026-12-17, on the Rust download manager (first live run after the TS queue was deleted). Not known whether it worked before.
- reproduction: Install a large GOG game (Alan Wake, 1207659037), wait for real progress (~20%), quit GameLib without pausing, relaunch; the download auto-resumes and shows 0%. Also: stop the download and press Install again; opens at 0%.
DATA_END

## Known evidence (from UAT)

- gogdl job total was 9670254802 before quit (22.02% done); 7771771512 on relaunch at 23:22:06, shown as 0%. Finished files were kept (.gogdl-resume); percent is computed against the remaining job size.
- Reinstall after stopping at 23:22:50 also opened at 0% with the same 7771771512 total, so the ~566 MB written by the 40 s run was not credited (not diagnosed; may be per-file resume of large files).
- Verifier's code reading: the GOG resume fold `ResumeBaselines` (parse/progress.rs:156) is an in-memory HashMap, so it does not survive a relaunch. Unconfirmed as the full cause.
- See .planning/phases/93-download-manager/93-UAT.md (G-93-1) and 93-VERIFICATION.md.

## Constraints

- Alan Wake was since deleted by the user; do not install, delete or modify the user's real games or launch the app against their profile. Live re-test is a human step: stop at a verify checkpoint for it.
- Another session may be working in this checkout: stage and commit only this session's files by explicit path. Do not push.
- Cargo: use CARGO_TARGET_DIR=../../GameLib-gate-target from src-tauri; filter test output to failures plus summary.
- No users yet: no back-compat or migration needed for persisted shapes.
- Separate accepted behavior (override in 93-VERIFICATION.md): the percent may dip below the pre-pause value after a resume; do not add a clamp that misreports.

## Current Focus

bug_class: bohrbug
hypothesis: CONFIRMED (see reasoning_checkpoint); fix applied and self-verified
test: live re-test by the user on a GOG download started after the fix
expecting: after quit + relaunch, once MB/speed figures appear, the percent is near where it stopped (a few points lower is fine), not 0%
next_action: none (resolved)

reasoning_checkpoint:
  hypothesis: "A GOG download resumed after a relaunch displays 0% because the whole-job total the resume fold divides by is held only in process memory (GogProgress.inner.baselines); gogdl prints that total only in the first, unresumed run, so the new process takes the remaining bytes as the baseline, the offset is 0, and gogdl's own 0.00 is emitted."
  confirming_evidence:
    - "User's log: first run of a new process printed 'Attempting to continue the download' and 'Progress: 0.00 0/7771771512'; GameLib logged 'Progress for Alan Wake: 0%'"
    - "Next run in that process displayed 56.82% = (7771771512 - 3430614218 + 74823724) / 7771771512, i.e. it folded against the truncated total, not 9670254802"
    - "RED tests: dropping the context between two runs over one folder yields 0.0 instead of 19.63 (Alan Wake totals) and 0.0 instead of 18.96 (recorded gogdl 1.3.0 output), while the same recordings in one context already pass"
  falsification_test: "If the two RED tests still report 0.0 once the total from the first context is available to the second, or if gogdl printed the whole-job total on a resumed run, the hypothesis is wrong."
  fix_rationale: "Gives the baseline the same lifetime as the thing it describes (gogdl's .gogdl-resume, which survives a quit). Taking it up only on gogdl's continuing line keeps a stale total off a fresh download, so no clamp and no misreport of a new job."
  blind_spots: "Depends on gogdl's log wording (an altGogdlBin that words it differently falls back to today's behaviour). A resume after changing DLC or language selection folds against the old total, as it already does within one process. Live app run not done here; Windows and Linux not exercised live. A download interrupted before this fix has no saved total."
  candidate_causes:
    - "code: baseline held in process memory only (confirmed)"
    - "data: gogdl credits only closed files (confirmed as the cause of the unmoved total after the 40 s run and of the accepted dip; not a cause of a drop to 0%)"
    - "environment/code (renderer): localStorage fold in hasProgress.ts (eliminated, backend emitted the 0%)"
  and_gate: "no. The in-memory lifetime alone produces 0% on relaunch. The repeated 0% after stop + Install also needed no file to have finished in the 40 s run, but that only matters because the baseline was already truncated; with the total kept that run shows 19.63%."

## Evidence

- timestamp: 2026-12-18
  checked: gogdl 1.3.0 source (public tag v1.3.0: task_executor.py, progressbar.py)
  found: `Progress:` total is `disk_size`, the sum over files NOT listed in `.gogdl-resume`; a file is listed only when it is closed. gogdl logs "Attempting to continue the download" iff `.gogdl-resume` exists. The resume file is removed by `shutdown()` (finished run, and also a fatal writer error), kept on SIGTERM.
  implication: a resumed run's total is by construction the remaining bytes; the whole-job total is only ever printed by the first, unresumed run. Partly written files are not credited (explains the 40 s / ~566 MB observation; this is the accepted dip).

- timestamp: 2026-12-18
  checked: ~/Library/Logs/gamelib/games/1207659037_gog/install.log.old and gamelib.log.old (read-only; app booted 23:29:55)
  found: first install of the new process (23:30:33): "Attempting to continue the download", first line `Progress: 0.00 0/7771771512`, GameLib logged `Progress for Alan Wake: 0%`.
  implication: direct observation of the symptom at the fold: new process, resumed run, baseline := remaining total, offset 0, display 0%.

- timestamp: 2026-12-18
  checked: ~/Library/Logs/gamelib/games/1207659037_gog/install.log and gamelib.log.old, next run in the SAME process (23:43:56, after the 23:42:21 abort)
  found: resumed with total 3430614218; GameLib displayed 56.82% when gogdl was at 74823724 done. (7771771512 - 3430614218 + 74823724) / 7771771512 = 56.82% exactly. Against the real whole-job total 9670254802 the figure is 65.3%.
  implication: confirms the hypothesis quantitatively. The fold itself works in-process; it folded against 7771771512, the truncated total learned after the relaunch, not 9670254802. A persisted baseline would have shown 19.63% at relaunch and 65.3% here.

- timestamp: 2026-12-18
  checked: update.rs, install.rs, install_stub.rs, golden_install.rs, frontend hasProgress.ts
  found: install and update share the one in-memory baseline map; abort keeps it, success and error clear it (error clear is asserted by two existing tests, in memory). The frontend only reads `<app>_<runner>_progress` from localStorage and nothing writes it, so no renderer-side fold is involved; the 0% is what the backend emitted (gamelib.log.old).
  implication: fix belongs in gamelib-gog's progress sink. Naive persistence would be unsafe: a saved total taken up by a later FRESH run of a smaller job would open above 0% with nothing downloaded. It must only be taken up by a run gogdl says it is continuing. A failed run must keep the saved copy, or a retry after a failure shows 0% again (gogdl keeps `.gogdl-resume`).

## Eliminated

- hypothesis: the renderer computes or resets the percent to 0 on relaunch (hasProgress.ts localStorage fold)
  evidence: gamelib.log.old shows the backend itself emitting `Progress for Alan Wake: 0%` for the resumed run; nothing in src/frontend writes the localStorage key the hook reads
  timestamp: 2026-12-18
- hypothesis: finished files are not kept, so the resumed download really does start from 0 (environment/data branch)
  evidence: job total fell 9670254802 -> 7771771512 -> 3430614218 across the runs and gogdl printed "Attempting to continue the download"
  timestamp: 2026-12-18
- hypothesis: the fold arithmetic in `resume_adjusted_percent` is wrong
  evidence: the second run in the same process displayed 56.82%, exactly the formula's value for the baseline it held
  timestamp: 2026-12-18

## Resolution

root_cause: |
  The GOG resume fold divides by the size of the whole download ("baseline"), which was held only in process memory
  (`GogProgress.inner.baselines`, gamelib-gog). gogdl prints that size only on the run that starts a download; a resumed
  run reports against the files not yet listed in `.gogdl-resume`. After a relaunch the new process took the remaining
  bytes as the baseline, so the offset was 0 and gogdl's own 0.00% was displayed. Stop + Install repeated the 0% because
  that truncated baseline was now held and no file had finished in the 40 s run (gogdl credits only closed files).
fix: |
  The baseline is also saved as it is learned, one file per app in
  `<appFolder>/gogdlConfig/heroic_gogdl/gamelib-resume-totals/<app>`, and offered to each run at its start. The parser
  takes it up only at gogdl's "Attempting to continue the download" line, so a fresh download is never measured against
  a stale size. A finished install or update removes the file; a failed one keeps it for the retry. No clamp.
oracle_type: specified (whole-game percent from UAT) + derived (fold formula over the logged Alan Wake totals and the recorded gogdl 1.3.0 transcripts)
verification:
  target_test:
    result: pass
    red_before_fix: "a_download_resumed_after_a_relaunch_reports_against_the_whole_game [0.0] != [19.63]; the_recorded_download_resumed_in_a_new_process_resumes_at_its_finished_bytes Some(0.0) != Some(18.96)"
  mutation_check:
    result: skipped
    reason_if_skipped: "cargo-mutants not installed (Stryker does not apply to Rust). Two hand mutants at the fix site instead: take-up disabled -> 6 tests fail; take-up unconditional -> a_fresh_download_after_a_relaunch_does_not_take_up_the_saved_total fails. Both killed."
  no_op_deletion:
    result: pass
    deletion_justified_by_rca: false
    note: additive; no behaviour deleted
  adjacent_tests:
    result: pass
    suites_run: ["cargo test -p gamelib-gog -p gamelib-gog-cli: 46 targets, 512 tests, 0 failed", "cargo clippy -p gamelib-gog --all-targets -- -D warnings: clean"]
    note: "one recorded golden case differs by intent (install--darwin--interrupted keeps the saved size), recorded as delta key gog-resume-baseline-outlives-the-process"
  revert_and_reconfirm:
    result: pass
    bug_returned_on_revert: true
    fixed_on_reapply: true
  human_live_retest: pass (user, 2026-12-18)
  guardrail_verdict: accepted
files_changed:
  - src-tauri/crates/gamelib-gog/src/parse/progress.rs
  - src-tauri/crates/gamelib-gog/src/progress_sink.rs
  - src-tauri/crates/gamelib-gog/src/game/install.rs
  - src-tauri/crates/gamelib-gog/src/game/update.rs
  - src-tauri/crates/gamelib-gog/tests/golden_install.rs
  - src-tauri/crates/gamelib-gog/tests/install_stub.rs
  - src-tauri/crates/gamelib-gog/tests/fixtures/golden/install/deltas.json

## Notes for close-out

- Nothing is committed yet. `.planning/debug/922-nile-sideload-windows-tests.md` is untracked and belongs to another session; do not stage it.
- Prettier check omitted on purpose: deltas.json and this file are both prettier-ignored (`--file-info`); rustfmt --check is clean on the changed Rust files.
- Not changed, seen while reading: before gogdl's first report (~3 s in the logs) the download screen renders a placeholder `0%` (`heroPercent` returns 0 for an undefined percent). Relevant to how the live re-test is judged.
