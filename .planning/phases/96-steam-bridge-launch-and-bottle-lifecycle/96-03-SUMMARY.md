---
phase: 96-steam-bridge-launch-and-bottle-lifecycle
plan: 03
subsystem: testing
tags: [golden, oracle, steam-bridge, helper-spawn, log-relay, registry, jest, rust-gate]
status: complete

requires:
  - phase: 96-steam-bridge-launch-and-bottle-lifecycle
    provides: GATE_TAGS with the 96 live-gate tags and the helper_protocol family (96-01)
provides:
  - the helper_spawn golden family (35 cases, floor 35) recorded from the real ensureHelperSpawned, classifyInitFlatError and createBridgeHelperRegistry
  - helperRig.ts, the scripted long-lived helper rig (createScriptedHelperRunner, captureHelperLogs, normaliseHelperSpawn, runChunkTimeline, plus scrubHelperText, flushMicrotasks, peekSettled) for 96-05 and 96-08
  - gate_tags.rs FAMILIES at 15 naming helper_spawn
affects: [96-06 helper/spawn.rs, helper/lines.rs and helper/registry.rs replay, 96-05, 96-08 (reuse helperRig), 96-26 tag floors]

actuals:
  tokens: 60000
  tasks: 2
  commits: 2
plan_head_before: 1ab61fa3015b00fa759bf686d156979ebf51c15a
plan_head_after: 35a5e46d4d9ea876879f6d35f4d92284fabe967c
commits: 2

tech-stack:
  added: []
  patterns:
    - "Scripted long-lived runner: a hand-driven LongLivedHandle (pushStdout, pushStderr, exit, close) with no process, socket or timer; a timeline of chunks is applied with a microtask flush after each item"
    - "Spawn recorded through the harness's own scriptSpawn and runHelper, so the step's spawns carry argv (program first) and a reply of id, cwd, sorted env keys and replaceEnv with no new contract member"
    - "Promise settlement is recorded with peekSettled (a race against an already-resolved sentinel): the value, or the string pending"

key-files:
  created:
    - src/backend/testUtils/steamBridgeOracle/helperRig.ts
    - src/backend/__tests__/oracle/steamBridgeHelperSpawn.oracle.test.ts
    - src-tauri/crates/gamelib-steambridge/tests/fixtures/golden/helper_spawn/ (MANIFEST.json and 35 helper_spawn--*.json cases)
  modified:
    - src-tauri/crates/gamelib-steambridge/tests/gate_tags.rs
    - src/backend/__tests__/steamBridgeInstallPortComplete.test.ts

key-decisions:
  - "Every relay line is held as recorded text: bridge helper [<appId>]: <trimmed line>, INFO for stdout and WARN for stderr, one log line per helper line, so the Rust relay is held to the exact text the census reads (SC2)"
  - "The entry state records portReady and initReady settlement (a value or pending), which the plan's entry shape did not list, because exit-with-no-listen and the trailing-line cases are about exactly that"
  - "The backend/logger mock and a partial node:fs mock (fake only paths under /fixed/, pass everything else to the real fs) live in the oracle test; the rig reads the logger mocks but mocks nothing itself"
  - "All cases are tagged none except two-appids-two-entries (two-games-at-once)"

patterns-established:
  - "Record before port: the Rust helper spawn, line grammar and registry in 96-06 replay this family"

requirements-completed: [STM-04]

duration: 25min
completed: 2026-12-10
---

# Phase 96 Plan 03: helper_spawn golden family Summary

**The native helper's spawn (argv, cwd, env keys, state-dir mkdir), LISTEN/READY/INIT line rules, census relay text and registry (stop, hasLive, shutdownAll, getConnection) recorded as a 35-case `helper_spawn` golden family from the real TypeScript over a scripted long-lived runner.**

## Accomplishments

- Task 1 (tracer): `helperRig.ts` and one full-mode unpinned spawn, `helper_spawn--full-unpinned-listen-ready-relay`: spawn (argv `<HELPER> --appid 206060 --port 0`, cwd `<STATE>/206060`, env keys `GAMELIB_BRIDGE_SECRET` and `PATH`, mkdir `0700`), the entry after LISTEN (port 64321) and after READY (`initOutcome: ok`), and the relay lines with levels. Compared on the default run, `fakeHomeIsolation` green, `gate_tags` names `helper_spawn` (FAMILIES 15).
- Task 2: the remaining 34 cases and the floor (`HELPER_SPAWN_FLOOR = 35`): spawns (pinned, identity-only with the 480 LISTEN rule, live entry reused whatever the second caller's identity flag, two appIds two entries, empty pin string), LISTEN rules (wrong appid, ports 1023/1024 and 65535/65536, split across chunks, second LISTEN), READY rules (failed, dylib-missing, one space ignored, before LISTEN, wrong appid), INIT failure (both known texts, other text, wrong appid, trailing line flushed after exit then close, B-WR-1), relay (stdout INFO and stderr WARN, empty and whitespace lines skipped, CRLF trimmed, interleaved, multi-line chunk, unterminated tail flushed on close), exit and registry (map leave, replaced child keeps the new entry, no-LISTEN exit settles port null and init false, stop, stop of an unknown appId, shutdownAll, getConnection only with port and secret) and the `classifyInitFlatError` vectors.
- Secret hygiene (T-96-05): the registry `spawnEnv` is the fixed `{ PATH: '/usr/bin' }`, the recorded env is KEYS only, and the per-spawn secret (asserted 64 lowercase hex), the helper path and the state dir never appear in any recorded byte (asserted per case).

## Carry-forward from 96-02 (done)

- Added the `helper_spawn` MANIFEST row to `KEPT` in `src/backend/__tests__/steamBridgeInstallPortComplete.test.ts` (that file is touched by this plan).
- The golden-families test title no longer hard-codes a count ("every family on disk, no hard-coded count") and its floor is 15, the real family count.
- That test passes (82 tests) and `npx prettier --check` on it is clean.

## Deviations from Plan

### Auto-fixed Issues

None required by a bug.

### Plan variances

**1. Case count and floor**
- The plan listed 34 cases; one more was recorded, `ready-wrong-appid-ignored` (the READY analogue of the LISTEN and INIT wrong-appid cases), so the family holds 35 and the floor is 35.

**2. Spawn `reply` carries no `timeline`**
- The tracer behaviour line mentioned a `timeline` in the spawn reply. A spawn is synchronous and the chunks arrive in later steps, so each chunks step records its timeline in its own `input` instead; the spawn reply holds `id`, `cwd`, `envKeys` and `replaceEnv`.

**3. Carry-forward file committed with Task 1**
- The `KEPT` row had to land with the first commit that created the `helper_spawn` directory, otherwise `steamBridgeInstallPortComplete.test.ts` would fail on that commit.

## Known Stubs

None.

## Threat Flags

None. No network endpoint, auth path, file access or schema was added; the recorder spawns nothing real.

## Issues Encountered

- `syncManifest` never lowers a committed floor, so re-recording the tracer-only version after the full run needed the `helper_spawn` folder removed first; the final manifest is `{ count: 35, floor: 35 }`.

## Self-Check: PASSED

- `src/backend/testUtils/steamBridgeOracle/helperRig.ts`, `src/backend/__tests__/oracle/steamBridgeHelperSpawn.oracle.test.ts`, `src-tauri/crates/gamelib-steambridge/tests/fixtures/golden/helper_spawn/MANIFEST.json` present; 35 `helper_spawn--*.json` cases on disk.
- Commits `cc249cdb8` and `35a5e46d4` are on the branch.
- jest (oracle, `fakeHomeIsolation`, `steamBridgeInstallPortComplete`), `cargo test -p gamelib-steambridge --test gate_tags`, `cargo fmt --check`, `pnpm codecheck`, scoped eslint and scoped prettier all green.
