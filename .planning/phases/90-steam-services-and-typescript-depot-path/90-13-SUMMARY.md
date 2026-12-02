---
phase: 90-steam-services-and-typescript-depot-path
plan: 13
subsystem: steam
tags: [rust, steam, refresh, golden-replay, steamsvc, mac-steam-source, shutdown]

requires:
  - phase: 90-steam-services-and-typescript-depot-path
    provides: 90-06 golden/refresh (42 cases); 90-08 SessionPolicy; 90-10 build_refresh_inputs, snapshot_metadata and apply_metadata_updates; 90-07 AuthTriggerState
provides:
  - refresh in gamelib-steamsvc (refresh, RefreshCall, RefreshHost, RefreshDeps, RefreshOutcome, ExecResult, InputsFn)
  - OwnerPort::games, OwnerPort::verify_flipped_native, and apply_refresh returning Result
  - golden_refresh replaying 41 of the 42 golden/refresh cases, plus tests for grant ordering, shutdown, a malformed reply and the answer shape
affects: [90-14, 90-18, 90.2]

status: complete
commits: 3
plan_head_before: bbfe2873cfd2927800d1d5eed239b69ebe7ac19c
plan_head_after: 061296e9caed967b070589dcf90d9ef089901bc4
actuals:
  tokens: 26000
  tasks: 3
  commits: 3

tech-stack:
  added: []
  patterns:
    - "A Refresh is one async fn over a Run struct: consume_grant first, a Registrant for the whole run, the CM call raced against the shutdown token, and the lease released after the body whatever it returned"
    - "The replay shares one call trace between the scripted CM and the scripted owner, so the order of calls ACROSS the two ports is compared, not only each port's own order"
    - "A transient fault the TypeScript scripted (an unreadable manifest) is injected through a builder seam (RefreshDeps::with_inputs_builder), because a file read cannot be made to fail on demand"

key-files:
  created:
    - src-tauri/crates/gamelib-steamsvc/tests/golden_refresh.rs
    - .planning/todos/pending/2026-12-02-steam-bridge-launch-target-backfill-runs-after-refresh-apply.md
    - .planning/todos/pending/2026-12-02-steam-refresh-writes-metadata-before-the-library-apply-that-can-fail.md
    - .planning/todos/pending/2026-12-02-steam-refresh-failure-answers-have-three-shapes.md
    - .planning/todos/pending/2026-12-02-steam-refresh-mac-fallback-emits-syncing-twice-and-builds-the-inputs-twice.md
  modified:
    - src-tauri/crates/gamelib-steamsvc/src/refresh.rs
    - src-tauri/crates/gamelib-steamsvc/src/ports.rs
    - src-tauri/crates/gamelib-steamsvc/tests/common/mod.rs

key-decisions:
  - "RefreshDeps carries a Shutdown handle (the shell passes global().clone()) instead of reading global() inside the run: the registrant and the token are the same ones, and a test can cancel its own handle without cancelling the process-wide token every other replay in the binary shares"
  - "OwnerPort::apply_refresh returns Result<RefreshReply, String>: the TypeScript apply could reject and the golden pins failed sync-failed then a rethrow; the production owner always answers Ok"
  - "A Refresh reply with no games array fails closed (sync-failed) instead of applying: Owner::apply_refresh replaces the whole library, so an empty list would wipe it"
  - "A cancelled shutdown token ends the run with failed owned-apps-failed, exec stderr shutting-down, the lease released and no reconcile (a reconcile is exit work)"
  - "RefreshHost.helper_path is an Option: None means no Mac Steam attempt, so the crate never runs a path a caller supplied (T-90-39)"

patterns-established:
  - "OwnerPort::verify_flipped_native has no default; the bare Owner implements it as a no-op and a production port wraps it (90-14)"

requirements-completed: [STM-02]

coverage:
  - id: D1
    description: "The whole Refresh runs in Rust: grant consumed first, CM lease or open-session reuse or deferral, the Mac Steam source with every recorded fallback, refusals and failures through restore-local then failed, the metadata and owner apply, the after-refresh reconcile, idle, release, and {exec, bridgeAppIds}"
    requirement: "STM-02"
    verification:
      - kind: unit
        ref: "src-tauri/crates/gamelib-steamsvc/tests/golden_refresh.rs#refresh_replays_what_the_typescript_recorded"
        status: pass
    human_judgment: false
  - id: D2
    description: "A grant is consumed by the Refresh it armed and by no other; a named non-Steam runner arms nothing; a cancelled shutdown token ends the run failed and releases the lease and the registrant; a reply with no games never empties the library"
    requirement: "STM-02"
    verification:
      - kind: unit
        ref: "src-tauri/crates/gamelib-steamsvc/tests/golden_refresh.rs"
        status: pass
    human_judgment: false
  - id: D3
    description: "The Mac Steam source runs against a real Mac Steam client with the bundled helper, and the bridge backfill timing change is observed"
    requirement: "STM-02"
    verification: []
    human_judgment: true
    rationale: "The helper spawn and the Mac Steam client are gamelib-steamcm's and the shell's; the crate is replayed over scripted ports. The 90.2 live gate's Mac items observe it."

duration: 100min
completed: 2026-12-02
---

# Phase 90 Plan 13: The Refresh in Rust Summary

**The whole Steam Refresh (`refresh.ts` plus `rustRefresh.ts`) now runs in `gamelib-steamsvc`, replaying 41 of the 42 golden/refresh cases through scripted CM, owner, keyring and config ports, with the grant, shutdown and fail-closed behaviours proven on top.**

## Performance

- **Duration:** about 100 min (2026-12-02T06:30:18Z to 08:10Z; much of it waiting on cargo builds)
- **Tasks:** 3 of 3 (Task 1 was the tracer)
- **Files:** 9 changed (5 created, 3 modified in code, 4 todos among the created), 3 commits

## Accomplishments

- **The Refresh (`refresh.rs`):** `refresh(deps, RefreshCall{roots, inFlight})` consumes the grant as its first statement and registers a shutdown `Registrant` for the run. With a grant it tries the Mac Steam source first (macOS, the shell's flag, a persisted SteamID64, a bundled helper), then leases through `SessionPolicy` (`store-exit` acquires as `user-refresh`). Without one it reuses an open session or defers (restore-local reconcile, `idle`, `exec: null`). Refusals restore local then emit `failed` (`logon-rejected` or `client-not-ready`); an empty SteamID does the same with no `syncing`. The CM call is raced against the shutdown token. The apply is the metadata compare-and-set, then the owner, then an after-refresh reconcile over the appIds the owner did not hold, grouped by bridge root exactly as `reconcileCalls` did, then `verify_flipped_native` on macOS. It answers `{exec, bridgeAppIds}` with `"<n> games synced"`.
- **Failure shapes kept as the TypeScript had them:** owned-apps failure and transport failure answer an exec with stderr (`Error: <message>` for a transport failure) after restore-local and `failed`; an apply failure emits `failed sync-failed` and returns `Err`; a Mac-path apply failure is an `Err`, not a fallback; every recorded Mac fallback reason continues to CM.
- **Ports:** `OwnerPort::apply_refresh` returns a `Result`, `games()` supplies `previousGames`, and `verify_flipped_native(app_ids)` is the arch-check hook the shell implements (90-14).
- **Replay:** `golden refresh: compared 41 floor 42`, with `PENDING` empty. The shared trace compares the call order across the CM and the owner; each case also compares emits, the answer, the `steam_metadata` file, the config document and the sign-in verdicts.
- **Beyond the goldens:** five tests (grant armed then consumed and a second Refresh deferring; a named non-Steam runner deferring; a cancelled shutdown during the CM call, with `drain` naming `steam-refresh` mid-run and empty after; a reply with no games failing closed; the call and answer wire shapes).
- **D-18 todos filed:** the backfill timing (P-03, `ready: live-gate`), metadata written before a possibly failing apply, the three failure shapes, and the Mac fallback's double `syncing`.

## Task Commits

1. **Task 1 (tracer): the granted CM Refresh** - `61d204de9`
2. **Task 2: deferral, refusals, failures, the Mac Steam source and fallbacks, restore-local with the arch verify** - `82d05ab6f`
3. **Task 3: grant ordering, shutdown, the malformed-reply guard, and the D-18 todos** - `061296e9c`

The tracer feedback gate ran as an automated re-run of Task 1's `<verify>` (default end-of-phase mode, automated-only verify): `golden refresh: compared 1`, clippy and fmt clean, before expansion.

## Verification

- `cargo test -p gamelib-steamsvc`: every suite passes; `--test golden_refresh`: 7 passed, printing `golden refresh: compared 41 floor 42`.
- `cargo clippy -p gamelib-steamsvc --all-targets -- -D warnings` and `cargo fmt -p gamelib-steamsvc --check`: clean.
- `! grep -n 'std::env' src/refresh.rs`: no match. `PENDING: &[&str] = &[]`.
- `pnpm planning-gates`: 12 of 12. The todos are prettier-ignored (`--file-info`).
- Acceptance: the tracer emits `syncing` then `idle` and calls `apply_refresh` once; `refresh--deferred-no-grant-no-session` makes exactly `steamcm_session_acquire_open` then one `restoreLocal` reconcile (asserted in the replay).

## Deviations from Plan

### Auto-fixed Issues

**1. [Rule 2 - Missing critical functionality] A reply with no games fails closed**
- **Found during:** Task 3
- **Issue:** `Owner::apply_refresh` replaces the whole library, so an `ok` reply with no `games` array, applied as an empty list, would wipe it.
- **Fix:** `apply_result` returns `Err("the Refresh reply holds no games")` before any write; the Refresh reports `sync-failed`. Tested.
- **Files modified:** `src/refresh.rs`, `tests/golden_refresh.rs`
- **Commit:** `061296e9c` (the guard landed in `61d204de9`)

**2. [Rule 3 - Blocking] Test scaffolding in `tests/common/mod.rs`, which the plan did not list**
- **Issue:** the replay must rewrite the Rust's arguments (the `<HOME>` spelling and the oracle's two-id allowlist), run a TypeScript write while the CM call is in flight, and compare call order across two ports.
- **Fix:** additive `ScriptedCm::with_arg_map`, `before_reply` and `with_trace`; no existing caller changed.
- **Commit:** `61d204de9`

**3. [Interface refinements, additive] Signatures differ from the plan's text**
- `RefreshHost` is `{is_mac, apple_silicon, mac_path_enabled, helper_path: Option<String>, known_fix: Arc<KnownFixCtx>}` (90-10 had already moved "knownfix dirs" to the context). `RefreshDeps` also holds the `steam_metadata` `Store`, a `Clock` and a `Shutdown` handle, and has an inputs-builder seam. The plan's `CmPort::refresh_library` is `CmPort::refresh`.

### Replay translations (not behaviour changes)

- **`refresh--not-a-rust-lease` is TypeScript-only** and is not replayed (named in `TS_ONLY`, counted in the manifest sum). It pinned the TypeScript `leaseIdOf` guard for a client with a SteamID and no Rust lease id; every lease the Rust session grants is a lease id, so the branch is unreachable.
- **`refresh--no-steamid`** was a stub lease with no CM call recorded; the replay turns it into the acquire (SteamID `""`), licence read and release it stands for.
- **The two inputs-read cases** inject the failing read through the builder seam (the oracle scripted the scan to reject). For `inputs-read-fails-sync-failed` only the rejection is compared, not its text, which is the transport's in the TypeScript.
- **Healthy verdicts** are not compared (the refresh recorder did not capture the one a granted acquire sends; golden/session pins it); `expired` is. The config document is compared without `wineVersion`, which the TypeScript bottle resolver wrote while resolving roots (the shim's part, P-04).
- **The backfill delta (P-03):** `refresh--bridge-bottle-backfill`'s recorded `steam_metadata` holds the TypeScript backfill's write and lost the Refresh's `metacritic_score` update to it. The Rust makes no backfill, so the replay expects the update applied instead, and asserts `bridgeAppIds` equals the bridge map's keys. No `deltas.json` exists (90-06's recorder did not create one); the delta is stated here and in the todo.
- **No other D-18 candidate was left unfiled:** apply-throws, the failure shapes and the Mac repeats have todos; `refresh--no-steamid` is TypeScript-stub-only and needs none.

**Total deviations:** 3 (one Rule 2, one Rule 3, one interface note), plus the named replay translations. **Impact:** none on the contract; the goldens still define every compared behaviour.

## Authentication Gates

None.

## Issues Encountered

- Windows and Linux legs are not run here; the replay normalises backslashes and the home to `<HOME>` as `refresh_inputs` does, so the three-OS CI legs are the proof.
- `OwnerPort::verify_flipped_native` is a no-op on the bare `Owner`; 90-14 must wrap it, or the Mac arch check silently never runs.
- 90-18 should send `bridgeRootByApp` for every app a ready bridge bottle can hold, not only library ids (carried from 90-10); the reconcile grouping here depends on it too.

## Known Stubs

None.

## Threat Flags

None. The mitigations hold: library writes go only through `OwnerPort` and `apply_metadata_updates` (T-90-38); the helper path comes from `RefreshHost`, never from the call, and `RefreshCall` rejects unknown fields (T-90-39, tested); the run holds a registrant and stops at the shutdown token (T-90-40, tested).

## Self-Check: PASSED

`refresh.rs`, `golden_refresh.rs` and the four todos exist; commits `61d204de9`, `82d05ab6f` and `061296e9c` are ancestors of HEAD.
