---
phase: 95-steam-bridge-install
plan: 01
subsystem: steam-bridge
tags: [rust, tauri, rustinvoke, gamelib-steambridge, verdict-schema, ci]

requires:
  - phase: 90.1-steam-install
    provides: gamelib-steaminstall (bridge_facts bottle helpers, sanitize_installdir_from)
  - phase: 90.2-steam-launch
    provides: gamelib-steamlaunch route.rs with the .bridge verdict schema this plan moves
  - phase: 89-steam-library-owner
    provides: gamelib-steamlib owner (metadata_entry, set_metadata_subkey, remove_metadata_subkey)
provides:
  - gamelib-steambridge crate (ops, ports, prod, verdict, launch_exe) and gamelib-steambridge-cli (--list, verdict_parse)
  - the .bridge verdict schema in gamelib_steambridge::verdict, imported by gamelib-steamlaunch with no re-export
  - steambridge_resolve_launch_exe end to end (TS shim, rustInvoke channel, shell handler, crate op)
  - three-OS CI registration of both crates
affects: [95-02, 95-03, 95-04, 95-05, 95-06, 95-07, 95-08, 95-09, 95-10, 95-11, 95-12, 95-13, 95-14, 95-15, 96, 97]

actuals:
  tokens: 20700
  tasks: 3
  commits: 3
plan_head_before: 786d1997a7015884893b8d83d48894a2bd861bf5
plan_head_after: a1843d97e016f5860551232b83840c475fa24370

tech-stack:
  added: []
  patterns:
    - "A bridge op is a crate fn behind ops::dispatch (strict serde decode, UTF-16-bounded ids, <op>:bad-args / :unknown-op / :panic / steambridge:not-ready), a shell handler that decodes the generated Args first, and one typed requestRustInvoke shim"
    - "The .bridge sub-record is the only thing a Rust write touches (BridgeStore over the steamlib owner)"

key-files:
  created:
    - src-tauri/crates/gamelib-steambridge/Cargo.toml
    - src-tauri/crates/gamelib-steambridge/src/lib.rs
    - src-tauri/crates/gamelib-steambridge/src/ops.rs
    - src-tauri/crates/gamelib-steambridge/src/ports.rs
    - src-tauri/crates/gamelib-steambridge/src/prod.rs
    - src-tauri/crates/gamelib-steambridge/src/verdict.rs
    - src-tauri/crates/gamelib-steambridge/src/launch_exe.rs
    - src-tauri/crates/gamelib-steambridge-cli/Cargo.toml
    - src-tauri/crates/gamelib-steambridge-cli/src/main.rs
    - src-tauri/crates/gamelib-steambridge-cli/tests/cli.rs
    - src-tauri/src/steambridge_dispatch.rs
    - src/backend/storeManagers/steam/session/bridgeShims.ts
    - src/backend/storeManagers/steam/session/bridgeReplies.ts
    - src/backend/storeManagers/steam/session/__tests__/bridgeShims.test.ts
  modified:
    - src-tauri/Cargo.toml
    - src-tauri/Cargo.lock
    - src-tauri/crates/gamelib-steamlaunch/Cargo.toml
    - src-tauri/crates/gamelib-steamlaunch/src/route.rs
    - src-tauri/crates/README.md
    - src-tauri/src/main.rs
    - src-tauri/src/rust_dispatch.rs
    - src-tauri/src/ipc_contract.rs
    - src/common/types/sidecarTransport.ts
    - src/common/types/ipc/rustInvoke.ts
    - src/backend/sidecar/__tests__/rustInvokeSchemas.test.ts
    - src/backend/__tests__/tauriShellSource.test.ts
    - src/backend/__tests__/steamServicesShimSchedule.test.ts
    - src/backend/__tests__/cargoFeatures.test.ts
    - .github/workflows/rust-test.yml
    - meta/__tests__/rustTestWorkflow.test.ts
    - .prettierignore
    - package.json

key-decisions:
  - "Research assumption A1 holds: the .bridge verdict schema moved byte for byte into gamelib-steambridge and gamelib-steamlaunch depends on it; cargo tree shows steamlaunch -> steambridge and no edge back"
  - "The stored-target arm needs no bottleName argument: every getBridgeBottleSettings arm (DRM runner, fallback engine, stock) goes through resolveBridgeBottleName, which is find_bridge_install_bottle else bridge_bottle_name_for"
  - "offline is a required boolean in the zod tuple and the crate's args; the stored arm ignores it (95-09's PICS arms read it)"

patterns-established:
  - "Moving schema code between crates: extract the byte range with sed into a new file, replace the old range with a use of the new path, move the schema's own unit test with it"

requirements-completed: []

coverage:
  - id: D1
    description: "steambridge_resolve_launch_exe runs end to end: TS shim sends one requestRustInvoke, the shell decodes and calls gamelib_steambridge::ops::dispatch, the answer is { exe } under the title's bridge bottle"
    requirement: STM-03
    verification:
      - kind: unit
        ref: "src-tauri/src/steambridge_dispatch.rs#steambridge_dispatch_answers_the_stored_launch_target"
        status: pass
      - kind: unit
        ref: "src/backend/storeManagers/steam/session/__tests__/bridgeShims.test.ts#steambridgeResolveLaunchExe sends its args on steambridge_resolve_launch_exe and returns the reply unchanged"
        status: pass
    human_judgment: false
  - id: D2
    description: "The .bridge verdict schema lives in gamelib-steambridge with no cycle, and gamelib-steamlaunch's golden_route replays unchanged (Pitfall 2)"
    requirement: STM-03
    verification:
      - kind: unit
        ref: "cargo test -p gamelib-steamlaunch (golden_route) and cargo test -p gamelib-steambridge verdict::tests"
        status: pass
    human_judgment: false
  - id: D3
    description: "Both crates are workspace members and in the three-OS rust-test.yml multi-crate step"
    requirement: STM-03
    verification:
      - kind: unit
        ref: "meta/__tests__/rustTestWorkflow.test.ts"
        status: pass
    human_judgment: false
  - id: D4
    description: "The STM-03 edge-coverage row is unresolved (spec-less edge probe); this plan's explicit edges are the non-numeric appId, the absent or unparseable record and the unsafe installdir, each answering { exe: null }"
    requirement: STM-03
    verification: []
    human_judgment: true
    rationale: "The edge-coverage row was never classified at plan time (PROHIB_ABSENT spec-less fallback); a human or the phase verifier decides whether the three edges are the whole edge set"

duration: 16min
completed: 2026-12-08
status: complete
---

# Phase 95 Plan 01: Bridge tracer Summary

**gamelib-steambridge crate with the `.bridge` verdict schema moved out of gamelib-steamlaunch and `steambridge_resolve_launch_exe` running from a TS shim through the shell dispatch, both crates in three-OS CI**

## Performance

- **Duration:** 16 min
- **Started:** 2026-12-08T03:50:00Z
- **Completed:** 2026-12-08T04:06:00Z
- **Tasks:** 3
- **Files modified:** 32 (14 created, 18 modified)

## Accomplishments

- One real op, `steambridge_resolve_launch_exe`, runs every layer later 95 plans reuse: crate, ports, op dispatch, shell handler, generated contract, TS shim, narrower, schedule row. It answers `{ exe: string | null }`: the stored `.bridge.launchTarget` joined under `steamapps/common/<sanitised installdir>` of the title's bridge bottle, backslash segments split.
- A1 verified: `verdict.rs` is a byte-for-byte move of the verdict section of `route.rs` (ScanArch through `parse_bridge_verdict`); `route.rs` imports from `gamelib_steambridge::verdict`, keeps only `read_bridge_verdict`, and re-exports nothing. `cargo test -p gamelib-steamlaunch` (golden_route included) is green.
- `gamelib-steambridge-cli` has `--list` and a real `verdict_parse` op, so the 95-12 census reads persisted verdicts through Rust.

## Task Commits

1. **Task 1: Tracer, steambridge_resolve_launch_exe through the shim, shell and crate over the moved schema** - `152982494` (feat)
2. **Task 2: Three-OS CI registration and the steambridge-cli scaffold** - `0c9adf8cf` (feat)
3. **Task 3: Crates README** - `a1843d97e` (docs)

**Plan metadata:** committed with this SUMMARY (docs: complete plan)

## Files Created/Modified

- `src-tauri/crates/gamelib-steambridge/src/verdict.rs` - the moved `.bridge` schema plus its own tests (round-trip of every declared key, the zod-only refusals, the moved twin test)
- `src-tauri/crates/gamelib-steambridge/src/launch_exe.rs` - the stored-target arm
- `src-tauri/crates/gamelib-steambridge/src/ops.rs` - `OPS`, `NOT_READY`, `dispatch` with strict decode and catch_unwind
- `src-tauri/crates/gamelib-steambridge/src/{ports,prod,lib}.rs` - `BridgeStore`, `BridgePaths` (with the x86 shim path), `BridgeCtx`, `OwnerBridgeStore`, `install`/`current`
- `src-tauri/src/steambridge_dispatch.rs` - boot context (no I/O), `rpc_steambridge_resolve_launch_exe`, tests
- `src/backend/storeManagers/steam/session/bridgeShims.ts`, `bridgeReplies.ts` - the shim and its fail-closed narrower
- `src-tauri/crates/gamelib-steambridge-cli/` - the fixed-argv CLI

## Decisions Made

See key-decisions. One more: the `RUST_STEAMBRIDGE_RESOLVE_LAUNCH_EXE` timeout class is the default (bounded, a file-system read), so it is in no `LONG_RUST_CHANNELS` or unbounded list; `dialogOptionForwarding.test.ts` stayed green without an edit.

## Deviations from Plan

### Auto-fixed Issues

**1. [Rule 2 - Missing critical functionality] Executable segment guard (T-95-01)**
- **Found during:** Task 1 (launch_exe.rs)
- **Issue:** The plan guards the installdir, but the stored `executable` is PICS data too. A segment of `..`, an absolute `/x` (which `PathBuf::push` would treat as a replacement), a drive colon or a NUL would let the joined path leave the bottle. The TS `join` has no such guard.
- **Fix:** `executable_segments` splits on both `\` and `/` (PICS uses both), drops empty and `.` segments as Node's `join` does, and answers `{ exe: null }` for a `..` segment, a `:` or a NUL. Crate tests cover each.
- **Files modified:** src-tauri/crates/gamelib-steambridge/src/launch_exe.rs
- **Committed in:** 152982494

**2. [Rule 3 - Blocking] Test-count and source-list pins**
- **Found during:** Task 1
- **Issue:** `rustInvokeSchemas.test.ts` and `tauriShellSource.test.ts` pin 256 channels and 256 router arms, and `main.rs` pins `SHELL_SOURCE_FILES` / `SHELL_SOURCE_PARTS`.
- **Fix:** 256 -> 257 with the history comment line; `steambridge_dispatch.rs` added to both source lists.
- **Files modified:** the two test files, src-tauri/src/main.rs
- **Committed in:** 152982494

**3. [Rule 3 - Blocking] The shell tests cannot use `tempfile`**
- **Found during:** Task 1
- **Issue:** the shell crate has no `tempfile` dev-dependency; adding one is out of scope.
- **Fix:** the shell tests probe a fictional home path that does not exist (the stored arm only probes it), so they touch no disk.
- **Committed in:** 152982494

**4. [Rule 1 - cargo fmt on a generated file] ipc_contract.rs**
- **Found during:** Task 1
- **Issue:** `cargo fmt -p gamelib-shell` reformatted the generated `ipc_contract.rs`, making `pnpm check:ipc-contract` report it stale.
- **Fix:** `pnpm gen:ipc-contract` restored it; the committed diff is the 18 generated lines only.
- **Committed in:** 152982494

---

**Total deviations:** 4 auto-fixed (1 Rule 2, 2 Rule 3, 1 housekeeping)
**Impact on plan:** None changes scope. `ipcSchemaSnapshot.json` is listed in the plan's files but the generator produced no change to it (it stayed current), so it is not in a commit.

## Issues Encountered

- **cargoFeatures.test.ts is red at commit `152982494`.** Task 1 adds `gamelib-steambridge` to `Cargo.lock`, and the lockfile crate-name pin lives in Task 2's file list, so that one test fails between the two commits and passes from `0c9adf8cf`. The plan scoped it that way.
- **A fresh worktree cannot `cargo test --bin gamelib-shell`** (tauri-build wants `src-tauri/binaries/gamelib-sidecar-<triple>` and `build/`). I created the 10-byte placeholder the CI placeholder step documents, and ran `pnpm exec vite build`. Both are gitignored, so nothing from that is committed.
- **Pre-existing failure, out of scope:** `steamlaunch_dispatch::tests::steamlaunch_dispatch_delete_route_reads_the_root_the_setting_and_the_record` fails here on macOS (its scripted install path `/usr/share/steam/...` only counts as a system library on Linux). It touches nothing this plan changed; logged in `deferred-items.md`. All other 1211 shell tests pass.

## User Setup Required

None - no external service configuration required.

## Known Stubs

None that block the plan's goal. Two deliberate unwired items, both scheduled: `resolve_launch_exe`'s `offline` flag is accepted and unread until 95-09's PICS arms, and `parseResolveLaunchExeReply` / `steambridgeResolveLaunchExe` have no TS caller until 95-13 (`wiredIn: '95-13'` in the schedule).

## Threat Flags

None. The one new channel and its file-system read are the plan's own trust boundary (T-95-01 to T-95-04); no new endpoint, auth path or schema at a trust boundary beyond them.

## Next Phase Readiness

- 95-02 onward can add ops to `ops::OPS`, ports to `ports.rs` and rows to the schedule on the proven shape.
- `requirements-completed` is left empty on purpose: STM-03 is the whole phase's requirement and this plan is its tracer slice. The phase verifier should close it.
- Windows and Linux legs of `rust-test.yml` were not run here (macOS only); the new crate's path code uses `PathBuf` joins and no `/`-literal assertions, but that is unproven off macOS.

---
*Phase: 95-steam-bridge-install*
*Completed: 2026-12-08*

## Self-Check: PASSED

Created files and the three task commits (152982494, 0c9adf8cf, a1843d97e) all exist and are ancestors of HEAD.
