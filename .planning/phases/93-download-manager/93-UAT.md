---
status: complete
phase: 93-download-manager
source: [93-VERIFICATION.md]
started: 2026-12-17T07:49:25Z
updated: 2026-12-27T00:00:00Z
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
result: pass — accepted by the operator 2026-12-27 with one known limit. 0.15.6 to 0.16.0 (99-UAT #6 macOS, #24 Windows, #63 Linux): the finished list and the queued items came over on all three. On macOS and Windows a GOG download paused by hand on 0.15.6 went on by itself at the first start of 0.16.0, because 0.15.6 does not store a pause; a pause made on 0.16.0 is kept.

### 5. Basic flows and bridge updates
expected: install and pause/resume work; a bridge 'Update now' runs the queued update; a bridge auto-update that finishes during play does not close the game
result: pass — run at the 98.5 gate, 2026-12-22 (98.5-UAT #25, #26, #30): install, pause and resume work; "Update now" on The Planet Crafter was cancelled once (notice shown), then ran to completion; four auto-updates finished while the game stayed open.

### 6. Cancel dialog deletes only the cancelled install
expected: 'Delete Files' removes only the cancelled install; a cancelled update offers no 'Delete Files'
result: pass — install half: Alan Wake here, WazHack at 98.5-UAT #25; only the cancelled install was removed. The other half, that a cancelled update offers no "Delete Files", has not been seen live. The operator closed the phase on 2026-12-27 with that check kept in todo 2026-12-27-cancelled-update-offers-no-delete-files-live-check.md.

### 7. CI on three OSes
expected: after main is pushed, the rust-test legs pass on macOS, Linux and Windows
result: pass — Rust test run 52013020459 on 93e5102dee (2026-12-26) succeeded on macOS, Linux and Windows. The red runs recorded here before (50041248806, 50218803095) are superseded.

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
passed: 10
issues: 0
pending: 0
skipped: 0
blocked: 0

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
