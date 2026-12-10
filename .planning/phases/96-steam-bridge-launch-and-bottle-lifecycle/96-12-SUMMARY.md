---
phase: 96-steam-bridge-launch-and-bottle-lifecycle
plan: 12
subsystem: steam-bridge
tags: [steam-bridge, golden, helper-ready, readiness-machine, rust]
status: complete

requires:
  - phase: 96-steam-bridge-launch-and-bottle-lifecycle
    provides: helper::ready (ensure_for_launch), wait_notice and the ports (96-07), the helper_ready golden family of 27 cases (96-05, 96-08), other_session::LaunchGuard (96-10)
provides:
  - "tests/golden_helper_ready.rs: every helper_ready case replayed through ensure_for_launch with the real LaunchGuard, floor 27"
  - "tests/helper_ports/mod.rs: case_ports and CasePorts (CaseSpawner, CaseProbe, CasePin, CaseOffline, CaseSeq, CaseRun, finish) built from a recorded case"
  - "tests/fixtures/golden/helper_ready/deltas.json: 26 cases, each with a tagged reason"
affects: [96-13 shell pin port (owns the pin wait and its lines), 96-17 TS cutover gate]

actuals:
  tokens: 17900
  tasks: 2
  commits: 2
plan_head_before: 782de358d9de8935174ebc491a342cbfbda66235
plan_head_after: 43ef029e9b38fd5e4c60598ff55f45dfcf35cdb9
commits: 2

tech-stack:
  added: []
  patterns:
    - "A recorded case becomes a scripted world: each port takes its answer from a queue the step loaded, a call the recording does not hold is a problem, and so is a recorded call the Rust never made (finish)"
    - "Offset-0 timeline items are delivered the moment the spawn returns; later items on the virtual clock; a probe spends the recorded connection's open time in virtual time"
    - "Deltas carry [tag]s and the replay checks the tag set of every listed case in both directions"

key-files:
  created:
    - src-tauri/crates/gamelib-steambridge/tests/golden_helper_ready.rs
    - src-tauri/crates/gamelib-steambridge/tests/fixtures/golden/helper_ready/deltas.json
  modified:
    - src-tauri/crates/gamelib-steambridge/src/helper/ready.rs
    - src-tauri/crates/gamelib-steambridge/tests/helper_ports/mod.rs
    - src-tauri/crates/gamelib-steambridge/Cargo.toml
    - src-tauri/Cargo.lock

key-decisions:
  - "The hold loop stops the failed helper before the wait notice is pushed (ready.rs). The recorded TS logged the stop first because its notice push awaits the title and the seq; the Rust notice is synchronous, so it logged them the other way round. Reordering is behavior-neutral and keeps the two lines greppable in the recorded order, so it is a fix and not a fourth delta."
  - "gamelib-steamfiles added as a dev-dependency of gamelib-steambridge so the replay answers the offline-mode port with the real steamfiles_read_loginusers_offline_mode reader over each case's seeded file (MostRecent user, else the only user, else None; a missing file is None). A path crate already in the tree: no package enters Cargo.lock."
  - "A handle's recorded unregisters (the TS process table's count) and a recorded pipe close are not compared: helper_spawn/deltas.json already records them as [unregister] and [close], the Rust helper being spawned through gamelib-proc. Kills, entries, spawns, runs, connections, frames, opens and virtual time are all compared."

patterns-established:
  - "Pin wait in virtual time: a recorded pin call with no reply is a pin that outlived its wait; the scripted pin advances the clock to the recorded spawn so the shell's own wait (96-13) is represented, not copied into the machine"

requirements-completed: [STM-04]

coverage:
  - id: D1
    description: "Every helper_ready case (27) replays through ensure_for_launch with the real LaunchGuard: answer, spawns, runs, probe connections, setup and notice frames, opens and virtual time equal the recording except the tagged deltas"
    requirement: "STM-04"
    verification:
      - kind: unit
        ref: "src-tauri/crates/gamelib-steambridge/tests/golden_helper_ready.rs#every_case_is_replayed_and_matches_the_recording"
        status: pass
    human_judgment: false
  - id: D2
    description: "The replay is strong: a mutated case, an empty family, a lowered floor, a delta that does not differ and a difference nobody listed each fail"
    verification:
      - kind: unit
        ref: "src-tauri/crates/gamelib-steambridge/tests/golden_helper_ready.rs#a_mutated_case_fails_the_replay"
        status: pass
    human_judgment: false

duration: 70min
completed: 2026-12-10
---

# Phase 96 Plan 12: helper_ready goldens Summary

**All 27 recorded helper_ready cases replay through the Rust `ensure_for_launch` with the real `LaunchGuard` over a recording-driven spawner, probe, pin, offline choice and notice sequence, equal to the TypeScript except three tagged, reasoned deltas.**

## Performance

- **Duration:** about 70 min
- **Completed:** 2026-12-10
- **Tasks:** 2 (a tracer, then every case)
- **Files modified:** 6

## Accomplishments

- `case_ports(case, home, state_root)` turns one recorded case into a scripted world. The spawner delivers each recorded timeline (offset 0 at spawn, later items on the virtual clock), the probe builds one `ProbeResult` per recorded connection from its answered frames and spends the recorded open time, the bounded runs answer the `--steam-playing-session` replies, and the order of runs and helper spawns is compared as recorded. `finish` reports a recorded call the Rust never made and a call the recording does not hold.
- `golden_helper_ready.rs` replays all 27 cases (report line `compared 27 floor 27`), including the two `helper-steam-wait` style holds (respawns 3,000 virtual ms apart, budget checked before each), the two-appIds case with two registry entries, the reused-480 and InitFlat-failed replacements, the reused-live entry (no pin, no guard, no spawn) and the other-session guard before the first spawn and before a hold respawn.
- Planted failures: a changed answer status, a dropped log line, a dropped connection, a changed spawn argument, a changed seq, a dropped open, a changed end time and an extra recorded spawn each fail; an empty family, a lowered floor, a delta that does not differ and an unlisted difference fail.
- Carry-forwards: the whole-number wait-notice seq compares equal as a JSON integer; the 25 ms slicing of the LISTEN/READY wait shows in no recorded outcome, frame, log or time, so it needs no delta; `not-logged-on-unreadable-launches` reads a missing file and gets `None`.

## Deviations from Plan

### Auto-fixed Issues

**1. [Rule 1 - Bug] Failed helper stopped after the wait notice instead of before**
- **Found during:** Task 2 (six hold cases differed only in the order of two log lines)
- **Issue:** the TS logged `stopBridgeHelper` before `bridged launch wait notice ... pushed`; the Rust pushed the notice first.
- **Fix:** `ready.rs` stops the failed helper first, then notifies, then starts Steam. No behavior changes beyond the order of two log lines; the 432 crate unit tests stay green.
- **Files modified:** src-tauri/crates/gamelib-steambridge/src/helper/ready.rs
- **Commit:** 43ef029e9b

**2. [Rule 3 - Blocking] Dev-dependency for the offline reader**
- **Issue:** the replay must answer the offline-mode port with the crate rule (MostRecent user, else the only user, else None), and gamelib-steambridge did not depend on gamelib-steamfiles.
- **Fix:** `gamelib-steamfiles = { path = ... }` under dev-dependencies. A path crate already in the tree (gamelib-steaminstall depends on it); `Cargo.lock` gains one dependency edge and no package.
- **Files modified:** src-tauri/crates/gamelib-steambridge/Cargo.toml, src-tauri/Cargo.lock
- **Commit:** 312ca2f4ac

**3. [Rule 2 - Scope] Task 1 file carries all tests, the later ones ignored**
- The tracer commit holds the full replay file with the non-tracer tests marked `#[ignore]` so its verify is green; the second commit removes the ignores. No behavior difference in the end state.

The three deltas the plan names are the only differences in `deltas.json` (26 cases): `[invalid-app-id]` (the non-numeric appId answer and log without the argument), `[spawn-line]` (no helper path and no pin path in the spawn line) and `[pin-port]` (the pin resolver's own wait and `steam api pin:` lines live in the shell's pin port, 96-13).

## Known Stubs

None.

## Threat Flags

None. T-96-26 is mitigated (`finish` fails on a recorded call never made, planted mutations fail, compared equals the floor, deltas listed per case with a reason); T-96-27 is mitigated (the two other-session cases replay the real guard before the first spawn and before a hold respawn, and a spawn before a playing answer would fail the spawn comparison).

## Self-Check: PASSED

- tests/golden_helper_ready.rs, tests/fixtures/golden/helper_ready/deltas.json: present
- commits 312ca2f4ac and 43ef029e9b: ancestors of HEAD
