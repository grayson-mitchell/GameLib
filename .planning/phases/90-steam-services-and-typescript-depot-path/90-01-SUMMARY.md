---
phase: 90-steam-services-and-typescript-depot-path
plan: 01
subsystem: testing
tags: [oracle, golden, keyring, steam, jest, rust-port]

requires:
  - phase: 89-steam-library-state
    provides: the steamLibOracle harness shape (write/compare goldens, manifest floor, fake HOME, pinned clock)
provides:
  - the steamServicesOracle harness every Phase 90 steamsvc golden family records through
  - golden/token (27 cases), golden/trigger (40 cases), golden/probe (9 cases) recorded from the TypeScript
affects: [90-02, 90-04, 90-05, 90-06, 90-07]

actuals:
  tokens: 38486
  tasks: 3
  commits: 3

tech-stack:
  added: []
  patterns:
    - "A scripted requestRustInvoke records keyring_* channels as `keyring` entries with pinned-clock atMs, every other channel as `rust` entries, and rejects an unscripted channel by name"
    - "Oracle case runners build the golden from `recordStep`, so the step key order is the Rust loader contract"
    - "A source-scan test keeps an oracle's input list complete against a private map (ORIGIN_TO_TRIGGER)"

key-files:
  created:
    - src/backend/testUtils/steamServicesOracle/harness.ts
    - src/backend/testUtils/steamServicesOracle/__tests__/harness.test.ts
    - src/backend/__tests__/oracle/steamSvcToken.oracle.test.ts
    - src/backend/__tests__/oracle/steamSvcTrigger.oracle.test.ts
    - src/backend/__tests__/oracle/steamSvcProbe.oracle.test.ts
    - src-tauri/crates/gamelib-steamsvc/tests/fixtures/golden/token/
    - src-tauri/crates/gamelib-steamsvc/tests/fixtures/golden/trigger/
    - src-tauri/crates/gamelib-steamsvc/tests/fixtures/golden/probe/
  modified:
    - .prettierignore

key-decisions:
  - "The harness exports `steamSvcGoldenMode()` (as the 89 harness exports `steamLibGoldenMode`) beside the `SteamSvcGoldenMode` type, so oracle tests read the mode from one place"
  - "Keyring channels are recorded only as `keyring` entries (not duplicated in `rust`), matching the case shape in the plan"
  - "golden/probe's thrown-read case uses a TokenStore double, because the real slot store is total and never rejects"

patterns-established:
  - "Floors are the recorded counts: TOKEN_FLOOR 27, TRIGGER_FLOOR 40, PROBE_FLOOR 9, each equal to its MANIFEST floor"

requirements-completed: [STM-02]

coverage:
  - id: D1
    description: "The steamServicesOracle harness: fresh fake HOME per case, pinned clock and TZ, scripted rustInvoke that rejects an unscripted channel by name, keyring recorder with times, manifest floor, retire and delta helpers"
    requirement: "STM-02"
    verification:
      - kind: unit
        ref: "src/backend/testUtils/steamServicesOracle/__tests__/harness.test.ts"
        status: pass
    human_judgment: false
  - id: D2
    description: "golden/token pins one keyring read per concurrent burst, the cached success, the 120 s failure memo window edges and the epoch invalidation as keyring call lists with fake-clock times"
    requirement: "STM-02"
    verification:
      - kind: unit
        ref: "src/backend/__tests__/oracle/steamSvcToken.oracle.test.ts"
        status: pass
    human_judgment: false
  - id: D3
    description: "golden/trigger pins the origin allowlist, the own-property guard, the non-Steam-runner refusal, the one-shot logon grant and the sticky latch"
    requirement: "STM-02"
    verification:
      - kind: unit
        ref: "src/backend/__tests__/oracle/steamSvcTrigger.oracle.test.ts"
        status: pass
    human_judgment: false
  - id: D4
    description: "golden/probe pins the boot probe outcome map and the trigger label over the real slot store"
    requirement: "STM-02"
    verification:
      - kind: unit
        ref: "src/backend/__tests__/oracle/steamSvcProbe.oracle.test.ts"
        status: pass
    human_judgment: false

duration: 25min
completed: 2026-12-02
status: complete
plan_head_before: 18b2f186f49263c26683ac6fa9d8266b34757403
plan_head_after: 166c6f42d9b3eb0ce2d170145ce974371e4ebc35
commits: 3
---

# Phase 90 Plan 01: Steam services oracle harness and token, trigger, probe goldens Summary

**A Phase 90 golden harness (`steamServicesOracle`) plus 76 goldens recorded from the TypeScript keyring token store, auth trigger and boot probe, so the Rust token source and trigger port in 90-07 replay recorded bytes instead of hand-typed expectations.**

## Performance

- **Duration:** about 25 min (start time was not captured at spawn; taken from the commit timestamps and the working session)
- **Tasks:** 3 of 3 (Task 1 was the tracer)
- **Files:** 85 changed (5 TypeScript files, `.prettierignore`, 79 golden fixtures)

## Accomplishments

- `harness.ts` copies the 89 harness shape and adds what Phase 90 needs: a scripted `requestRustInvoke` that records `keyring_*` calls with pinned-clock `atMs`, a `recordStep` that closes a step in the contract's key order, `seedSteamConfig`/`snapshotSteamConfig` over the real store layer, a recording sign-in outcome wrapper, `GateTag` including the six 90.2 gate items, and `retiredCases`/`recordDelta`/manifest guards.
- golden/token (27 cases): present, absent and both unreadable classes; `rustInvoke timed out` classifies as timeout; five concurrent readers issue one `get`; success and absent are cached; the failure memo is pinned at +119 000, +119 999, +120 000 and +120 001 ms; a memo hit keeps the original failure class; epoch invalidation drops an in-flight success, never lets an in-flight failure arm a memo, and a read issued after the invalidation does not join the superseded fetch; write and clear invalidate first and repopulate on success, and a failed write or delete leaves the cache invalidated.
- golden/trigger (40 cases): every origin in `ORIGIN_TO_TRIGGER` (a source scan fails the test if the list drifts), the three unmapped browse origins, `steam-store-exit` arming `store-exit` and never `user-refresh`, the four Steam-inclusive runner shapes, `gog`/`legendary`/other named runners and case-mismatched `Steam`/`ALL` never arming or unlocking, the hostile origins (`__proto__`, `constructor`, `mount`, `push`, empty, non-strings, prototype-chain names), the one-shot grant (consume twice, last note wins, survives a later startup note, reset), and the latch for every deliberate trigger.
- golden/probe (9 cases): signed-out with the flag absent or false answers `unknown` with no keyring call and label `startup`; signed-in present, absent, timeout, unavailable and thrown read answer `healthy`, `expired`, `unknown`, `unknown`, `unknown`; a second probe is served from the cache or the failure memo with no second `get`.
- `.prettierignore` carries the gamelib-steamsvc fixtures line, so `npx prettier --file-info` on a fixture reports `ignored: true`.

## Task Commits

1. **Task 1 (tracer): harness and first golden/token case** - `bee988c80`
2. **Task 2: the rest of golden/token** - `a58fed373`
3. **Task 3: golden/trigger and golden/probe** - `166c6f42d`

The tracer feedback gate ran as an automated re-run of Task 1's `<verify>` (default `end-of-phase` mode, automated-only verify): it passed before expansion.

## Verification

- `pnpm exec jest --runTestsByPath` over the four test files: 4 suites, 99 tests, passing in compare mode (`GAMELIB_WRITE_STEAMSVC_GOLDEN` unset).
- Three manifests with `count == floor`: token 27/27, trigger 40/40, probe 9/9.
- `npx prettier --check` over every TypeScript file written; `npx eslint` clean; `tsc` reports nothing in the new files.

## Decisions Made

See `key-decisions` above. All goldens were recorded by the TypeScript under `GAMELIB_WRITE_STEAMSVC_GOLDEN=1`; nothing is hand-typed and nothing is recorded from Rust.

## D-18 candidates

Wrong-looking behaviours recorded as they are. The Rust plan that copies each one files the todo.

| Case | What looks wrong | Suggested severity |
| ---- | ---------------- | ------------------ |
| `token--failed-clear-leaves-invalidated` | `clearToken()` resolves void when `keyring_delete` rejects, so a sign-out whose Keychain delete failed looks successful to its caller, and the next read returns the still-stored token (a signed-out session can come back). Also `token--failed-write-leaves-invalidated`: a failed write is silent to the caller. This is the documented totality design, but the caller cannot react. | medium |
| `trigger--boot-probe-unlocks-and-stays-unlocked`, `trigger--second-deliberate-note-returns-false`, `trigger--grant-survives-a-later-startup-note` | `currentTriggerLabel()` follows the most recent note, so after an unlock it reads `startup` or the later trigger. The type doc says it returns "the trigger that unlocked the gate". Only a log label is affected. | minor |
| `token--rustinvoke-timeout-is-timeout` (classifier) | `classifyKeyringFailure` matches `timeout` or `timed out` anywhere in the message, so a `keyring:unavailable:` message that happens to contain either word classifies as `timeout`. | minor |

## Notes for 90-02 (the Rust loader)

- `seed.config` is the parsed `steam_store/config.json` including the store envelope (`"__internal__": {"gamelib": {"schemaVersion": 1}}`), recorded as the store layer writes it. A case with no file has `seed.config: null`.
- A case input that held an `undefined` argument is recorded with a flag, since JSON has no undefined: `runnerUndefined: true` / `originUndefined: true` on a `noteRefreshTrigger` step.
- A `keyring` entry for `set` carries `value` (the secret) and `slot`; for the other ops `slot` is the first argument. `reply` and `reject` are exclusive; `reject` is the error message.
- Trigger and probe steps record `result` as `{ returned | outcome, label, unlocked }`.
- No `deltas.json` exists for any family yet.

## Deviations from Plan

None - plan executed exactly as written. Two small additions inside the plan's scope: the harness exports `steamSvcGoldenMode()` beside the `SteamSvcGoldenMode` type (oracle tests read the mode through it), and the case lists are larger than the plan's floors (27 token, 40 trigger, 9 probe against 11, 20 and 6) because the memo-window edges, the epoch variants and the grant interactions were each worth pinning for the port.

## Issues Encountered

- `TRIGGER_FLOOR` was first set to 41 against 40 cases; the manifest guard caught it. The manifest was deleted and re-recorded, because a rewrite never lowers a committed floor by design. No fixture content changed.

## Known Stubs

None.

## Threat Flags

None. The only new surface is test-only code and fixtures; every secret in a golden is the synthetic `fake-refresh-token-0001` (asserted per token case) and paths are rewritten to `<HOME>`.

## Next Phase Readiness

90-02 can create the `gamelib-steamsvc` crate and its `tests/` loader against the three families; 90-04, 90-05 and 90-06 record their families through the same harness.

## Self-Check: PASSED

- Created files exist: the five TypeScript files and the three MANIFEST.json files.
- Commits exist on HEAD: `bee988c80`, `a58fed373`, `166c6f42d`.
