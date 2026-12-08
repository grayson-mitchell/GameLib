---
phase: 95-steam-bridge-install
plan: 21
subsystem: steam-bridge
tags: [steam, bridge, bottle, rustinvoke, gate, gap-closure]
requires:
  - phase: 95-20
    provides: the shared-bottle uninstall shim deleted, leaving steamlib_bridge_uninstalled with no TS caller
  - phase: 95-22
    provides: meta/bridgeCensus.ts without the bare shared-bottle clause
provides:
  - the steamlib_bridge_uninstalled rustInvoke channel retired (TS constant, zod schema, generated contract, shell arm); the crate op stays
  - a cross-language gate that no production source looks up the bare shared bridge bottle
affects: [95.3]
tech-stack:
  added: []
  patterns: [retire an uncalled channel and keep its crate op (90.2-26), a walk-and-strip gate with planted proofs and a scan floor]
key-files:
  created:
    - src/backend/__tests__/sharedBridgeBottleRetired.test.ts
  modified:
    - src/common/types/sidecarTransport.ts
    - src/common/types/ipc/rustInvoke.ts
    - src-tauri/src/ipc_contract.rs
    - src-tauri/src/rust_dispatch.rs
    - src-tauri/src/steamlib_dispatch.rs
    - src-tauri/crates/gamelib-steamlib/src/dispatch.rs
    - src/backend/__tests__/steamLibChannelParity.test.ts
    - src/backend/__tests__/tauriShellSource.test.ts
    - src/backend/sidecar/__tests__/rustInvokeSchemas.test.ts
key-decisions:
  - "The gamelib-steamlib OPS entry, dispatch arm, owner bridge_uninstalled and tests/dispatch.rs stay: the 95.3 Rust bridge uninstall reaches them in process; RETIRED_OPS pins the retirement"
  - "R2 matches the bare name as a whole literal or as a path segment between quotes or separators, because the planted case 'Bottles/GameLibSteamBridge/drive_c' has the name preceded by a slash, not a quote"
requirements-completed: [STM-03]
status: complete
duration: 35min
completed: 2026-12-08
commits: 2
plan_head_before: bdbbed868521b663db81fa0caa1bd7e6649a7604
plan_head_after: 7dd6b9095f58b69e43a9b08e074443abb0a0089b
actuals:
  tokens: 14000
  tasks: 2
  commits: 2
---

# Phase 95 Plan 21: Retire the uncalled bridge-uninstall channel and gate the shared bottle Summary

The uncalled `steamlib_bridge_uninstalled` rustInvoke channel is retired the 90.2-26 way, and a new gate fails if any TS or Rust production source looks up the bare shared `GameLibSteamBridge` bottle.

## Tasks

1. **Tracer: retire the channel** (`a2350b76a`). Parity test first: `steamlib_bridge_uninstalled` added to `RETIRED_OPS` and its pinned list, three assertions red. Then the constant and both `sidecarTransport.ts` list entries, the `rustInvoke.ts` import and schema, the `rust_dispatch.rs` arm and `rpc_steamlib_bridge_uninstalled` went, and `pnpm gen:ipc-contract` regenerated `ipc_contract.rs` (the snapshot JSON never named it, so it did not change). The crate op, the owner method and `tests/dispatch.rs` stay, with a one-line comment beside the OPS entry. Counts with dated notes: shell dispatch arms 258 to 257 (`tauriShellSource.test.ts`), `RUST_INVOKE_CHANNELS` 258 to 257 (`rustInvokeSchemas.test.ts`). Only the crate, `RETIRED_OPS` and the dated notes name the channel now.
2. **The gate** (`7dd6b9095`). `sharedBridgeBottleRetired.test.ts` walks 1,800+ non-test files (TS, TSX, CJS, JS under `src` and `meta`; `.rs` under `src-tauri/src` and every crate's `src`), cuts Rust at the first `#[cfg(test)]`, strips comments, and applies R1 (`DEFAULT_BRIDGE_BOTTLE_NAME` outside definitions, imports, the two prefix forms and the `bridgeBottle.ts` dirname idiom), R2 (bare literal or path segment) and R3 (`resolveBridgeBottleName`). It was green on the live tree on the first run, so 95-17 to 95-22 missed no site and no source fix was needed. Planted proofs cover each rule, the comment and `#[cfg(test)]` exemptions and the old census clause shape (bare name fires, `GameLibSteamBridge-` prefix alone does not). Anti-vacuity: the 1,800 floor, `meta/bridgeCensus.ts` scanned, `fn find_bridge_install_bottle` in the scanned `bridge_facts.rs`, `export function findBridgeInstallBottle` in `bridgeBottle.ts`, and an empty directory failing the floor. The 95-22 carry-forward item is done.

## Verification

- `pnpm gen:ipc-contract` then `pnpm check:ipc-contract`: up to date.
- jest: steamLibChannelParity, tauriShellSource, rustInvokeSchemas, steamLibShimSchedule (697 pass) and sharedBridgeBottleRetired plus steamBridgeInstallPortComplete (50 pass).
- `pnpm codecheck`, eslint on the new test and prettier on the touched TS: clean.
- `cargo test --bin gamelib-shell steamlib` (8) and `cargo test -p gamelib-steamlib --test dispatch` (20): pass. rustfmt clean on the three edited Rust files.
- `grep -rn resolveBridgeBottleName src meta` outside the gate: 0 (HEAD was 47 at plan time).
- `pnpm find-deadcode`: the seven pre-existing knip type findings only, none from this plan's files.

## Deviations from Plan

**1. [Rule 1 - Bug] `rustInvokeSchemas.test.ts` pinned a channel count of 258 that the plan did not list.** The "exactly one schema per RUST_INVOKE_CHANNELS entry" assertion failed after the retirement. Lowered to 257 with a dated note (the plan's "any steamlib channel count drops by one, with a note"). Commit `a2350b76a`.

**2. [Rule 1 - Bug] A planted comment case in the gate used a bare ` * ` line outside a block comment**, which is code to the stripper. Rewrote it as a real `/** ... */` block. Commit `7dd6b9095`.

Otherwise the plan ran as written.

## Known Stubs

None.

## Threat Flags

None. T-95-54 (regression to shared-bottle lookup) is mitigated by the gate; T-95-55 (uncalled channel) by the retirement.

## Self-Check: PASSED

- FOUND: src/backend/__tests__/sharedBridgeBottleRetired.test.ts
- FOUND: commits a2350b76a and 7dd6b9095 are ancestors of HEAD
