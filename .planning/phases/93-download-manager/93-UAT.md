---
status: partial
phase: 93-download-manager
source: [93-VERIFICATION.md]
started: 2026-12-17T07:49:25Z
updated: 2026-12-18T07:02:58Z
---

## Current Test

[testing complete]

## Tests

### 1. Quit mid-download and relaunch
expected: the download resumes with its files kept; record the displayed percent and the bytes downloaded separately (the GOG percent baseline is in memory only, so it may open near 0%)
result: pass — GOG half only (Alan Wake). Quit at 22.02% of a 9.67 GB job; on relaunch it restarted by itself as a 7.77 GB job (finished files kept) and displayed 0%. Display bug logged as G-93-1. The native Steam head variant was not run.

### 2. A paused download stays paused across a restart
expected: pause a download, quit, relaunch; it is still paused and does not start on its own
result: pass

### 3. Retry after a stall
expected: SIGSTOP gogdl, wait 8 minutes for the stall trip, retry the same game; the retry starts (WR-02 leaves open that it may be refused as already running)
result: pass — gogdl frozen at 23:34:23, stall trip at 23:42:21 (480s), next queued game started the same second, frozen processes cleaned up; user confirmed the retry of the same game starts.

### 4. Queue and history survive a signed-build upgrade
expected: the finished list and the queued items are intact after upgrading a signed build
result: blocked
blocked_by: release-build
reason: "User: defer. Needs two signed builds; deferred to the Phase 98 gate. Checked 2026-12-18: signed 0.15.5 and 0.15.6 exist but neither contains gamelib-downloads, so 0.15.6 can serve as the pre-93 build; no signed build with Phase 93 exists yet."

### 5. Basic flows and bridge updates
expected: install and pause/resume work; a bridge 'Update now' runs the queued update; a bridge auto-update that finishes during play does not close the game
result: blocked
blocked_by: third-party
reason: "User: defer. Install and pause/resume seen working in tests 1-3; bridge 'Update now' and auto-update-during-play not run (needs a bridged Steam game with a pending update, Steam sign-in expired). Deferred to the Phase 98 gate."

### 6. Cancel dialog deletes only the cancelled install
expected: 'Delete Files' removes only the cancelled install; a cancelled update offers no 'Delete Files'
result: blocked
blocked_by: third-party
reason: "Install half passed: user cancelled Alan Wake with Delete Files at 23:44:29; only its folder was removed, the other game folders remain. Cancelled-update half not run (needs a game with a pending update); deferred to the Phase 98 gate."

### 7. CI on three OSes
expected: after main is pushed, the rust-test legs pass on macOS, Linux and Windows
result: blocked — no green three-OS run to judge; the download-manager tests themselves pass on Windows (CI) and macOS (local)
blocked_by: third-party
reason: "Rust test run 50041248806 on 7434834053, run twice. Ubuntu: runner hit 'No space left on device' both times, no test result. macOS: job never acquired a hosted runner both times. Windows: gamelib-downloads 113/0 on attempt 1; job red on steambridge tests, 6 shell tests in Steam/Legendary code and the clippy ratchet (4 warnings in phase-93 files, see G-93-2). Local macOS at d8007ef6f1: cargo test -p gamelib-downloads 113 passed, 0 failed. Linux unverified. Run 50218803095 on 71691cdaaa (2026-12-18): all three legs red. Ubuntu: no space left again. macOS: 2 launch replay tests and 1 shell steamlaunch test fail. Windows: 36 steambridge and 2 drm setup tests, 3 shell tests and the clippy ratchet fail; the multi-crate step also timed out. No failure seen in a download-manager file."

### 8. Accept the 93-04 narrowing
expected: developer accepts that a resumed GOG run can report a lower percent than where it paused (18.96% after 23.48% on the real recording); override text is in 93-VERIFICATION.md
result: pass — accepted by the user; override added to 93-VERIFICATION.md. The drop to 0% stays a bug (G-93-1).

### 9. Accept the 93-14 narrowing
expected: developer accepts that the bridge hand-off calls stop(false) only after cancelled, install-mode and failed router/settle runs; override text is in 93-VERIFICATION.md
result: pass — accepted by the user; override added to 93-VERIFICATION.md.

### 10. Review the plans' must-not statements
expected: developer confirms the unresolved must-not statements in the plans hold, or names one that does not
result: pass — accepted by the user on the verifier's sample (no violation found); not a line-by-line audit.

## Summary

total: 10
passed: 6
issues: 0
pending: 0
skipped: 0
blocked: 4

## Gaps

- gap_id: G-93-1
  truth: "A resumed GOG download displays progress against the whole game, so it reopens near where it stopped"
  status: resolved
  reason: "User first reported: fail, started from 0; then: installing again 'seems' to start at 0 again. Test 1 passed (files were kept); the display is recorded as a minor bug."
  severity: minor
  test: 1
  evidence: "gogdl job total 9670254802 before quit (22.02% done), 7771771512 on relaunch at 23:22:06 shown as 0%. Reinstall after stopping at 23:22:50 also opened at 0% with the same 7771771512 total, so the ~566 MB written by the 40 s run was not credited (cause not diagnosed; may be per-file resume of large files)."
  resolution: "Fixed in 398a840c16: the whole-download size is saved to disk and used when gogdl says it is continuing. Live re-check by the user 2026-12-18: pass."
  artifacts: []
  missing: []
- gap_id: G-93-2
  truth: "Phase 93 code adds no new warnings to the per-platform clippy ratchet"
  status: resolved
  reason: "Windows clippy ratchet in CI run 50041248806 reports four new warnings in phase-93 files (other new Windows warnings are outside the phase)"
  severity: minor
  test: 7
  evidence: "crates/gamelib-downloads/src/actor.rs:489 incompatible_msrv; src/downloads_dispatch.rs:889 cloned_ref_to_slice_refs; src/downloads_handoff.rs:872 err_expect; src/downloads_launch_gate.rs:879 redundant_closure"
  resolution: "Fixed in 5578e7789e: the actor's runner test now uses is_none() OR-ed with is_some_and (stable 1.70, within the 1.77.2 MSRV); the three shell tests use slice::from_ref, expect_err and map_or(0, Arc::strong_count). The from_ref line was rustfmt-wrapped in 42b439cff6. No site is cfg-gated, so macOS lints the same code: at 42b439cff6 cargo +1.99.1 clippy --workspace --all-targets gave a darwin ratchet PASS with 0 warnings, downloads tests 113/0, shell downloads_ tests 170/0. Windows was not re-run here; its ratchet leg stays red on 9 warnings outside phase 93 (signin, sideload, steambridge and nile dispatch, gamelib-nile progress.rs). No ratchet baseline was edited."
  artifacts: []
  missing: []
