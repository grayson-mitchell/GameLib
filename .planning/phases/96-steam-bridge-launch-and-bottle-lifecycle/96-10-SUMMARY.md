---
phase: 96-steam-bridge-launch-and-bottle-lifecycle
plan: 10
subsystem: steam-bridge
tags: [rust, steam-bridge, other-session, play-here, golden-replay, helper]
status: complete

requires:
  - phase: 96-steam-bridge-launch-and-bottle-lifecycle
    provides: HelperCtx and the helper ports (96-02, 96-04), the shared recording ports in tests/helper_ports (96-04), the other_session golden family (96-09)
provides:
  - "helper::other_session: OtherSessionVerdict (to_json, is_playing), read_other_session, LaunchGuard (new, check), launch_guard, KickResult, kick_other_session, play_here, play_here_value"
  - tests/golden_other_session.rs, replaying all 36 other_session cases
  - other_session/deltas.json, three rejected-run cases
affects: [96-12 and 96-13 wire other_session::launch_guard (LaunchGuard) into the readiness machine, 96-15 puts the single read and play_here on the wire]

actuals:
  tokens: 14500
  tasks: 2
  commits: 2
plan_head_before: ef4f70f4082ea059149d095ef9253c371d164590
plan_head_after: 91a442e08bd7cea19e37155915e1aa95c064b919
commits: 1

tech-stack:
  added: []
  patterns:
    - "A bounded HelperRun with argv [helper, subcommand...]: no spawn, timer or handle in the module; the settle wait goes through HelperClock"
    - "Replay harness over a local ScriptedRun and a VirtualClock, one LaunchGuard per appId per case, deltas applied as a tagged transform and checked both ways"

key-files:
  created:
    - src-tauri/crates/gamelib-steambridge/src/helper/other_session.rs
    - src-tauri/crates/gamelib-steambridge/tests/golden_other_session.rs
    - src-tauri/crates/gamelib-steambridge/tests/fixtures/golden/other_session/deltas.json
  modified:
    - src-tauri/crates/gamelib-steambridge/src/helper/mod.rs

key-decisions:
  - "A recorded run that rejects replays as the HelperRun spawn-failure answer (code None, empty output), which logs its no-code line; three cases carry the [run-rejects] delta (the TS production runner also turned every throw into code null)"
  - "A shutdown during the 2,000 ms settle ends LaunchGuard::check with Unknown(\"shutting-down\") and no second read or log line (the TS sleep could not be aborted)"
  - "The stderr tail is cut by characters, not bytes, so a multi-byte tail cannot split a code point"
  - "A last stdout line that is JSON but not an object (an array too) is no result line; the TS let an array through to a silent helper-failed, the verdict is the same"

patterns-established:
  - "Askable gate shared by the read and the kick: disabled, unsupported-platform, helper-missing, in the TS order"

requirements-completed: [STM-04]

duration: 40min
completed: 2026-12-10
---

# Phase 96 Plan 10: other-session guard and Play-here kick Summary

**The other-session guard and the Play-here kick in Rust (`helper/other_session.rs`), fail-open arm for arm like the TS, with all 36 recorded `other_session` cases replaying equal except three rejected-run cases carried as a tagged delta.**

## Accomplishments

- `read_other_session` runs `[<helper>, "--steam-playing-session"]` through the reused `HelperRun` port with a 10 s bound; `playing` only from a signed-in `otherSessionPlaying: 1`; every unaskable or failed path is `unknown` (`disabled`, `unsupported-platform`, `helper-missing`, `signed-out`, `helper-failed`, or the helper's own `unavailable` reason).
- `LaunchGuard` (the name 96-13 wires into the readiness machine): a signed-out reading then `clear` sleeps 2,000 ms on `ctx.clock` and reads again; a repeated unknown reason logs once; a `playing` verdict logs the refusal every time.
- `kick_other_session` runs `--steam-kick-other-session --wait 8` with a 15 s bound and succeeds only on `cleared` (`Cleared`) or `nobody-playing` (`AlreadyClear`); every other outcome is an `Err` word logged once as `Steam play-here: could not clear the other session (<reason>)<detail>`.
- `play_here` answers false for an appId that is not 1 to 10 ASCII digits and runs nothing; `play_here_value` is the same for the renderer's untyped argument (a non-string is false), so the 96-15 wire has the typed boundary the TS had.
- A log line carries only the last 300 characters of the trimmed stderr, never the raw stream (T-96-22); no line names the helper path.
- `tests/golden_other_session.rs` replays `read`, `guard`, `kick` and `playHere` steps and compares the answer, every helper run (argv with the helper spelled `<HELPER>`, and the bound), the log lines with level, the virtual time of the step, and that nothing reached the frontend, bus or opener. Report line: `golden other_session: compared 36 floor 36`. Mutation tests (verdict, settle time, bound, argv, dropped log, unknown op) each fail the replay.

## Task Commits

Tasks 1 and 2 were written and verified together and landed as one commit (the tracer test passes inside it as `the_playing_verdict_replays_from_the_recording_through_the_rust_read`):

1. Tasks 1 and 2: `0e93aa0991` feat(96-10): port the other-session guard and Play-here kick, replay every other_session case
2. `91a442e08b` feat(96-10): expose `other_session::launch_guard` (the name 96-13 wires), with a unit test that each call is a fresh guard

## Verification

- `cargo test -p gamelib-steambridge --test golden_other_session`: 7 passed, `golden other_session: compared 36 floor 36`.
- `cargo test -p gamelib-steambridge --lib helper::other_session`: 22 passed.
- `cargo test -p gamelib-steambridge` (whole crate): no failure.
- `cargo clippy -p gamelib-steambridge --all-targets -- -D warnings`: clean. `cargo fmt -p gamelib-steambridge --check`: clean.
- No prettier check: the touched files are `.rs` and a `deltas.json` under a prettier-ignored fixtures tree is data, as in the other golden families.

## Deviations from Plan

### Auto-fixed Issues

**1. [Rule 1 - Bug] A rejected recorded run cannot replay as a throw**
- **Found during:** Task 2 (reading the recorded cases before writing the replay)
- **Issue:** `other_session--read-run-throws`, `--kick-run-throws` and the third step of `--guard-unknown-reason-logged-once` record a run that rejects through the TS test seam. A `HelperRun` cannot throw; a spawn failure is `code: None` with empty output, and the TS production runner (`createSteamInstallAppRun`) turned every throw into exactly that, so the "exit null, no result line" line is what production logs.
- **Fix:** the replay maps a recorded reject to the port's spawn-failure answer and adds the no-code warn line to the expected logs; the three cases are listed in `other_session/deltas.json` with the `[run-rejects]` tag, and the replay checks the list both ways (a listed case that did not need it fails, an unlisted one that did fails; with the delta off the three cases fail). The plan expected no delta; this is the one it could not avoid.
- **Files modified:** `tests/golden_other_session.rs`, `tests/fixtures/golden/other_session/deltas.json`
- **Commit:** `0e93aa0991`

**2. [Process] Tasks 1 and 2 share one commit**
- The module was written whole, so the tracer was not committed apart from the rest. Both tasks' verify commands pass at that commit.

## Known Stubs

None.

## Threat Flags

None. T-96-21 (kick reachable only through `play_here`; the launch path only reads, and no other function calls `kick_other_session`), T-96-22 (300-char tail) and T-96-23 (10 s and 15 s bounds through `HelperRun`) are mitigated as the plan states.

## Carry-forward

- 96-13 wires `LaunchGuard` into the readiness machine (`other_session::launch_guard(app_id)` returns a fresh `LaunchGuard`, then `check(&ctx)`, one guard per ensure call).
- 96-15 puts `play_here_value` and the single `read_other_session` on the wire.

## Self-Check: PASSED

- FOUND: src-tauri/crates/gamelib-steambridge/src/helper/other_session.rs
- FOUND: src-tauri/crates/gamelib-steambridge/tests/golden_other_session.rs
- FOUND: src-tauri/crates/gamelib-steambridge/tests/fixtures/golden/other_session/deltas.json
- FOUND: commit 0e93aa0991
- FOUND: commit 91a442e08b
