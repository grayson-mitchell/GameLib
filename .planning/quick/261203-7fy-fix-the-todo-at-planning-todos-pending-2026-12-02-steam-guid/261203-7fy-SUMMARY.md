---
phase: quick-261203-7fy
plan: 01
subsystem: steam
tags: [steam, client-setup, installer, download, golden-deltas]
status: complete
requires: []
provides:
  - "ClientSetup::fetch_payload: only an installer this process downloaded whole is launched"
  - "client_setup/deltas.json with its gate"
  - "download_whole and loopback proof of the shell's download"
affects: [gamelib-steamsvc, gamelib-shell]
key-files:
  created:
    - src-tauri/crates/gamelib-steamsvc/tests/fixtures/golden/client_setup/deltas.json
    - .planning/todos/pending/2026-12-03-steam-bottle-provisioning-runs-any-steamsetup-exe-already-in-redist.md
  modified:
    - src-tauri/crates/gamelib-steamsvc/src/client_setup.rs
    - src-tauri/crates/gamelib-steamsvc/src/ports.rs
    - src-tauri/crates/gamelib-steamsvc/tests/golden_client_setup.rs
    - src-tauri/src/steamsvc_dispatch.rs
    - .planning/todos/completed/2026-12-02-steam-guided-install-launches-a-truncated-installer-left-by-a-failed-download.md
decisions:
  - "The remembered download is memory (an async-locked Option<u64> size), not a marker file"
commits: 4
plan_head_before: a4ebbf37f
plan_head_after: 53fbf85b1593830e49358f8894d2c70da3ed1e89
actuals:
  tasks: 3
  commits: 4
---

# Phase quick-261203-7fy Plan 01: Guided Steam install launches only a whole installer Summary

The guided Steam client install launches only an installer this process downloaded whole: `ClientSetup::fetch_payload` remembers the finished size in memory behind an async lock held across the download, so a truncated file left by an older build or a killed app is replaced first and overlapping starts share one download.

## Commits

| Hash | Subject |
| --- | --- |
| `974b6e483` | test(quick-261203-7fy): spell the replay's home in slashes so the client_setup golden replays on Windows |
| `099160041` | fix(quick-261203-7fy): launch the guided Steam installer only if this process downloaded it whole (Task 1) |
| `0be4e8d35` | test(quick-261203-7fy): prove the shell's installer download over a real connection (Task 2) |
| `53fbf85b1` | docs(quick-261203-7fy): close the truncated-installer todo and file the bottle sibling (Task 3) |

## What was done

- **Windows harness fix (before Task 1).** `golden_client_setup` was already red on Windows at HEAD. The cause was in the test only: `spell_home` turned backslashes into slashes in the text but searched for the home with its backslashes, so `<HOME>` never matched a `C:\Users\...` temp dir. It now spells the home in slashes too. No recording and no comparison changed beyond the path spelling, and production code was not involved.
- **Task 1 (tracer).** `fetch_payload` in `client_setup.rs`; `start_guided_client_install` always calls it. `SpawnPort::download` documents that `Ok` means a whole file and `Err` or an abandoned call leaves `dest` untouched. The two `already-downloaded` goldens are documented deltas in `client_setup/deltas.json` and replay against their no-file twins through `replayed_case` (same pattern as `signin_qr/deltas.json`); the gate `the_documented_deltas_are_exactly_those_this_replay_treats_differently` holds the delta set equal to the cases that seed a file under `steam_store/redist/`.
- **Task 2.** `download_to` refuses non-https and calls the new `download_whole` (same code, shutdown passed in). Two loopback tests: a table over four replies (short Content-Length, chunked with no end chunk, whole Content-Length, whole chunked), each over an older file at the final name; and a download abandoned after 4 of 10 bytes, then a whole one to the same `dest`. `finish_download`'s doc was reworded.
- **Task 3.** The todo moved to `completed/` with a `## Resolution (2026-12-03)`; the bottle sibling todo was filed; `graphify update .` ran after the last code commit (graphify-out is not tracked).

## Verification (this Windows host)

- `cargo test -j 2 -p gamelib-steamsvc`: 136 passed before any change (after the harness fix), 141 passed after, 0 failures. `golden client_setup: compared 23 floor 23`.
- RED run, before the fix: the four new lib tests all failed for the right reasons (no download before the launch of a cut file; a failed download still launched; a cut file not downloaded again; the overlap launch saw a half-written file). After: lib `client_setup` 11 passed.
- `cargo +1.99.1 clippy -j 2 -p gamelib-steamsvc --all-targets -- -D warnings`: clean. `cargo fmt -p gamelib-steamsvc --check`: clean.
- `git diff --name-only --diff-filter=MD 101a5446f -- .../golden/client_setup`: empty (no recorded case or MANIFEST edited).
- `pnpm exec jest --runTestsByPath` for `steamSvcClientSetup.oracle.test.ts` and `steamServicesPortComplete.test.ts`: 2 suites, 61 tests passed.
- `cargo test -j 2 --bin gamelib-shell steamsvc_dispatch`: 47 passed (45 before, plus two). `rustfmt --edition 2021 --check src/steamsvc_dispatch.rs`: clean. `cargo +1.99.1 clippy --bin gamelib-shell --tests`: 0 findings in `steamsvc_dispatch.rs` (the 18 warnings are in other files).
- Task 2 step 4 (the tests can fail): with `download_whole` writing straight to `dest` (`let part = dest.to_path_buf()`), both loopback tests failed; restored afterwards and the diff has no trace of it. The stand-in also showed hyper's own errors: `IncompleteBody` for the short Content-Length body and `unexpected EOF during chunk size line` for the cut chunked body.
- `pnpm planning-gates`: 12/12 passed. The Task 3 verify chain passed.

## Deviations from Plan

### Auto-fixed Issues

**1. [Rule 3 - Blocking] `golden_client_setup` red on Windows at HEAD**
- **Found during:** pre-task baseline (brief from the orchestrator)
- **Issue:** `spell_home` could not match a backslash home against slashed text.
- **Fix:** slash-spell the home inside `spell_home`. Test harness only.
- **Files modified:** `src-tauri/crates/gamelib-steamsvc/tests/golden_client_setup.rs`
- **Commit:** `974b6e483`

**2. [Rule 1 - Bug, in my own test code] loopback stand-in wrote line breaks, not CRLF**
- **Found during:** Task 2 first run (the stand-in never saw the end of the request head, so requests timed out after the 60 s read timeout)
- **Fix:** rewrote the escapes; not a production issue. Not committed in the broken form.

No other deviations. The wait for the baseline count in the plan said "lib module has 7 tests": confirmed (7), now 11.

## Not run / owed

- The live guided install (real UAC prompt and the real Valve installer on Windows, `open` of the dmg on a Mac): owed to `90-UAT.md` item 2 in Phase 90.2. Nothing live was run.
- The Linux and macOS legs of the crate and shell tests: not run here (the platform is injected, so the replays and unit tests do run for all three platforms on this host, but the host-specific rename and file-handle behaviour of the loopback tests ran on Windows only; CI is ubuntu).
- The `PLAN_HEAD_BEFORE` ledger file of protocol 0c was not written; `plan_head_before` is the HEAD at the start (`a4ebbf37f`) and `commits: 4` was measured with `git rev-list --count a4ebbf37f..HEAD`.

## Known Stubs

None.

## Threat Flags

None. The test-only loopback listeners bind `127.0.0.1:0` inside tests.

## Self-Check: PASSED

- Files present: `deltas.json`, the new bottle todo, the completed todo (checked by the Task 3 verify chain); the pending copy is gone.
- Commits present: `974b6e483`, `099160041`, `0be4e8d35`, `53fbf85b1` (listed by `git log`).
