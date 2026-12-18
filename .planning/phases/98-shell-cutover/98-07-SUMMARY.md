---
phase: 98-shell-cutover
plan: 07
subsystem: ipc
tags: [native-router, store-embed, golden-oracle, gamelib-app, app-shell, rust, tauri, sidecar-cutover]

requires:
  - phase: 98-shell-cutover
    provides: 98-01's NativeHost::app_call seam and closed AppOp enum; 98-06's floors (345 / 271 / 277 and the census rows) that this plan lowers
provides:
  - the ten in-app store-embed renderer channels answered by the Rust router (nine invokes and the bounds send), on the app-shell slice
  - gamelib_app::store_embed, a Tauri-free leaf holding the ten-channel table, the repack of the renderer's args into the Rust parsers' wire shape, and the reply coercion
  - 58 goldens recorded from the real TypeScript before it was deleted, replayed by a Rust test with a case floor
  - src-tauri/src/store_embed_native.rs, the validators and handlers (open, hide, show, close, back, forward, reload, navigate, takeNavEvents, setBounds)
affects: [98-13, 98.5]

case_count: 58
case_floor: 58
deltas: none

channels_made_native:
  invoke: [storeEmbedOpen, storeEmbedHide, storeEmbedShow, storeEmbedClose, storeEmbedBack, storeEmbedForward, storeEmbedReload, storeEmbedNavigate, storeEmbedTakeNavEvents]
  send: [storeEmbedSetBounds]

rust_channels_without_a_ts_caller:
  owner: 98-13
  note: "the shell arms in rust_dispatch.rs, the constants in sidecarTransport.ts and meta/fixtures/store-embed-wire-args.json are left in place; tauriShellSource.test.ts and steamFocusRefreshWire.test.ts still name them"
  channels:
    - RUST_STORE_EMBED_OPEN (store_embed_open)
    - RUST_STORE_EMBED_SET_BOUNDS (store_embed_set_bounds)
    - RUST_STORE_EMBED_HIDE (store_embed_hide)
    - RUST_STORE_EMBED_SHOW (store_embed_show)
    - RUST_STORE_EMBED_CLOSE (store_embed_close)
    - RUST_STORE_EMBED_TAKE_NAV_EVENTS (store_embed_take_nav_events)
    - RUST_STORE_EMBED_BACK (store_embed_back)
    - RUST_STORE_EMBED_FORWARD (store_embed_forward)
    - RUST_STORE_EMBED_RELOAD (store_embed_reload)
    - RUST_STORE_EMBED_NAVIGATE (store_embed_navigate)

files_deleted:
  - src/backend/sidecar/storeEmbedFlowRegistration.ts
  - src/backend/store/storeEmbedSeam.ts
  - src/backend/sidecar/__tests__/storeEmbedFlows.test.ts
  - src/backend/sidecar/__tests__/storeEmbedWireContract.test.ts
  - src/backend/sidecar/__tests__/ipcSchemas/storeEmbed.test.ts
  - src/backend/testUtils/storeEmbedOracle/harness.ts
  - src/backend/testUtils/storeEmbedOracle/__tests__/storeEmbedOracle.test.ts

actuals:
  tokens: 68000
  tasks: 3
  commits: 3
plan_head_before: b2d01b09cea724784cdfed301716bf2efdf1becb
plan_head_after: f9cd327072d296dbe91352dd1498cd3f221e86fe

tech-stack:
  added: []
  patterns:
    - "A TypeScript handler is recorded once into goldens by an env-flag recorder (default mode compares), the recorder is deleted with the handler, and a Rust replay test holds the record behind a case floor and a MANIFEST count"
    - "A pure Tauri-free leaf crate owns the wire repack and the reply coercion; the shell binary only validates and calls the entry point through one closed AppOp variant"
    - "A channel's zod refusals become valid/invalid vectors in nativeChannels.json, so the router test replays the refusals the deleted schema fixture used to hold"

key-files:
  created:
    - src-tauri/crates/gamelib-app/src/store_embed.rs
    - src-tauri/crates/gamelib-app/tests/golden_store_embed.rs
    - src-tauri/crates/gamelib-app/tests/fixtures/golden/store_embed/ (58 goldens and MANIFEST.json)
    - src-tauri/src/store_embed_native.rs
  modified:
    - src-tauri/Cargo.toml
    - src-tauri/src/main.rs
    - src-tauri/src/native_router.rs
    - src-tauri/src/ipc_contract.rs
    - src-tauri/crates/gamelib-app/src/lib.rs
    - src/common/types/ipc/nativeChannels.json
    - src/common/types/ipc/native.ts
    - src/common/types/ipc/storeEmbed.ts
    - src/common/types/ipc/channelSchemas.ts
    - src/common/types/ipc/index.ts
    - src/common/types/ipc/ipcSchemaSnapshot.json
    - src/preload/api/storeEmbed.ts
    - src/backend/sidecar/handlers.ts
    - src/backend/sidecar/bootstrap.ts
    - src/backend/services/types.ts
    - src/backend/testUtils/testShellState.ts
    - src/frontend/screens/WebView/__tests__/epicEmbedSurfaceContract.test.ts
  deleted: see files_deleted

key-decisions:
  - "StoreEmbedOp is a type alias for gamelib_app::store_embed::Channel instead of a second enum: the ten-channel set has one source and cannot drift between the leaf crate and the router"
  - "No deltas.json: every golden is a case where Rust answers what the TypeScript answered, so there is no deliberate difference to record. JSON.stringify echoes keys in insertion order and serde_json sorts them, so the recorder scripts malformed answers with sorted keys and the replay compares values"
  - "A rect sent with no embed open (store_embed_set_bounds:no-webview:) is a quiet no-op in the send's failure log, as the ResizeObserver ticks before the first open and after a close; every other bounds failure is one logged line and never rejects the send"
  - "The embed's error strings are fixed prefixes plus platform-library messages and never carry a renderer URL (verified by reading each emit site), so T-98-18 needs no redaction; the embed's own URL policy stays the only gate (T-98-17)"
  - "The nine handlers are generated by one invoke_handler! macro in store_embed_native.rs, so their registration, validation and reply path cannot differ per channel"
  - "The ipcSchemas/storeEmbed.test.ts zod tables are deleted, with their valid and invalid vectors moved into nativeChannels.json, where native_manifest_vectors_valid_accept_invalid_reject replays them against the Rust validators"

requirements-completed: []

coverage:
  - id: D1
    description: "storeEmbedHide answered by Rust end to end (tracer): replies pinned by goldens recorded from the real TypeScript, TS handler deleted"
    requirement: RET-01
    verification:
      - kind: unit
        ref: "cargo test -p gamelib-app --test golden_store_embed (3: replay, coverage of every channel and shape, vacuity guards); cargo test --bin gamelib-shell store_embed_native"
        status: pass
      - kind: integration
        ref: "pnpm check:ipc-contract up to date; npx jest flowRegistrationCensus storeEmbedFlows"
        status: pass
    human_judgment: false
  - id: D2
    description: "The other nine channels (open, show, close, back, forward, reload, navigate, takeNavEvents and the setBounds send) answered by Rust with the zod refusals reproduced, and every TS handler and zod entry deleted"
    requirement: RET-01
    verification:
      - kind: unit
        ref: "cargo test --bin gamelib-shell store_embed (109 passed) and native_router (42 passed, incl. manifest vectors over the ten channels); 58 goldens replayed"
        status: pass
    human_judgment: false
  - id: D3
    description: "The TS hop is gone: the registration, the seam and its holder wiring, the two tests, the oracle harness and the zod fixture test are deleted, with their facts moved to goldens, manifest vectors and Rust wire-contract tests"
    requirement: RET-01
    verification:
      - kind: integration
        ref: "git grep createStoreEmbedSeam -- src/backend exits 1; git grep \"storeEmbedFlowRegistration.ts'\" -- src/frontend exits 1; pnpm codecheck clean; jest over src/backend src/common src/frontend src/preload meta (1024 suites passed, 0 failed after the floors); pnpm build:sidecar; pnpm smoke:sidecar PASS"
        status: pass
    human_judgment: false
  - id: D4
    description: "Every floor the deletions turned red is lowered to its exact measured count with a dated 98-07 comment; no gate was weakened; the clippy ratchet and backend-di-ceilings hold"
    requirement: RET-01
    verification:
      - kind: integration
        ref: "pnpm backend-di-ceilings PASS; pnpm find-deadcode PASS (301 baselined); clippy ratchet PASS (darwin, toolchain 1.99.1); cargo test --bin gamelib-shell (1842 passed, 1 failed: the known macOS steamlaunch delete-route test)"
        status: pass
    human_judgment: false
  - id: D5
    description: "A live embed (Steam store, Epic on macOS, wiki) opens, tracks bounds on resize, navigates back, forward and reload, drains in-embed link clicks into Back availability, hides and shows across a route change, and closes, now that Rust answers every channel"
    requirement: RET-01
    verification: []
    human_judgment: true
    rationale: "A real child webview, its geometry on both titlebar styles and a page-initiated navigation cannot run under unit tests; the sub-phase's live gate exercises them."

duration: ~3h
completed: 2026-12-18
status: complete
---

# Phase 98 Plan 07: The in-app store embed served by Rust Summary

**The ten store-embed renderer channels (nine invokes and the `storeEmbedSetBounds` send) are answered by the Rust router on the app-shell slice, over 58 goldens recorded from the real TypeScript before it was deleted, and the whole TS hop (registration, seam, holder wiring, two tests, the oracle harness) is gone.**

## What was done

- **Task 1 (tracer), `d4c80559f7`:** recorded the goldens first. `testUtils/storeEmbedOracle/harness.ts` drove the real `registerStoreEmbedFlows` over a fake ipc registry and a scripted `requestRustInvoke`, recording `{channel, args, the rust call it made, the reply, the failure line}` for 58 cases (a MANIFEST of `{count: 58, floor: 58}`; `GAMELIB_WRITE_STORE_EMBED_GOLDEN=1` writes, the default compares). `gamelib_app::store_embed` was added as a Tauri-free leaf: the `Channel` table (renderer name, Rust name), `repack` (the renderer's args into the Rust parsers' object shape, with the sidecar's refusals as `Refusal`), and `answer`/`reply` (the coercion of the embed's answer, with `{status: 'error', error}` kept for the handle arms). `store_embed_native.rs` and `AppOp::StoreEmbed` carry `storeEmbedHide` end to end; the TS hide handler and its zod entry are deleted. The tracer gate (golden replay, manifest, router tests, contract regeneration, codecheck) was green before expanding.
- **Task 2, `196334efaa`:** the other nine channels. An `invoke_handler!` macro generates the eight remaining invoke handlers beside hide; `parse_set_bounds` validates the bounds send (a finite non-negative rect, no extra key) and `run_set_bounds` runs it on the `app-shell` slice worker, logging a failure and never rejecting. The nine manifest entries carry the zod refusals as valid and invalid vectors, `native.ts` types them, and every TS handler, the zod tables and `ipcSchemas/storeEmbed.test.ts` are deleted. The oracle test keeps the table and the manifest check but no longer re-runs a deleted handler (`DELETED_CHANNELS`).
- **Task 3, `f9cd327072`:** deleted `storeEmbedFlowRegistration.ts`, `store/storeEmbedSeam.ts`, the `storeEmbed` holder in `services/types.ts` and its wiring in `bootstrap.ts`, `handlers.ts` and `testShellState.ts`, `storeEmbedFlows.test.ts`, `storeEmbedWireContract.test.ts`, and the oracle harness and its test (goldens and MANIFEST stay as the record). `StoreEmbedBounds` and `StoreEmbedNavEvent` moved to `common/types/ipc/storeEmbed.ts`. Pins moved (below). `epicEmbedSurfaceContract.test.ts` lost its two blocks over the deleted source (the `coerceNavState` surface rules and the `storeKey` on the open payload); both are now in the goldens (`back-malformed-surface`, `take-nav-events-epic-event`, `take-nav-events-event-without-surface-accepted`, `open-store-key-reaches-the-wire`), and its index.tsx block stays and passes.

**Sidecar-served renderer channels after this plan: 74** (84 after 98-06, minus the ten).

## Pins moved with the changes

Every floor was lowered only to the exact measured count and only for what this plan removed; each carries a dated "N -> M at Phase 98 plan 98-07" comment.

| Pin | Before | After |
| --- | --- | --- |
| 14 non-test `src/backend` walk floors (9 `*ShimSchedule`, `nativeChannelOwnership`, 4 router tests) | 345 | 343 |
| `moduleStateCensus` / `DEFAULT_MIN_BACKEND_FILES` (`meta/backendDiCeilings.cjs`) | 271 | 269 |
| `portSliceGate.BACKEND_FILES_FLOOR` (read by `engineWinePortComplete`) | 277 | 275 |
| `nativeSeamPortComplete` scan floor | 1199 | 1198 |
| `steamServicesPortComplete` scan floor | 1095 | 1093 |
| `steamInstallPortComplete`, `steamBridgeInstallPortComplete` scan floor | 1200 | 1199 |
| `diPhaseGates` nonTestSources (66.1, 66.3) / flow registrations | 270 / 12 | 268 / 11 |
| `bootSourceShape` registration files | 12 | 11 |
| `appShellImportGate`, `gameDetailsImportGate` sidecar file floor | 36 | 35 |
| `ipcDomainCensus` `FILES_FLOOR` and the on-disk file count | 11 | 10 (declaration total stays 290: `ipc/storeEmbed.ts` declared none) |
| `flowRegistrationCensus` | `storeEmbedFlowRegistration.ts` row 9+1; floor 67; modules floor 11 | row deleted; floor 57; modules floor 10 |
| `ipcSchemaCoverage` invoke floor | 68 | 58 (measured 61 registered; the same 3-wide scan-miss margin) |
| `testContainment` classified lists | `storeEmbedFlows.test.ts`, `storeEmbedWireContract.test.ts` listed | both removed with their prose |

The walk-floor decrements differ per walk (2 on most, 1 on the install and bridge-install walks) because each walk reads a different set; every one is the measured count and was found by running the suite, not assumed.

## Deviations from Plan

**1. [Rule 3 - Blocking] `cargo fmt --all --check` fails at HEAD on files this plan does not own**
- **Issue:** `src-tauri/src/{ipc_contract.rs,main.rs,downloads_dispatch.rs}` are not rustfmt-clean at the phase's start (`deferred-items.md`, item 1).
- **Fix:** checked every Rust file this plan writes with `rustfmt --check --edition 2021 <files>` (clean) and did not chain the workspace check.

**2. [Rule 1 - plan wording corrected] `StoreEmbedOp` is an alias, not a second enum**
- **Issue:** the plan names `StoreEmbedOp::{Open, SetBounds, ...}` as its own enum.
- **Fix:** `pub(crate) type StoreEmbedOp = gamelib_app::store_embed::Channel`, so the closed ten-channel set is declared once, in the leaf crate the goldens test; a variant added in one place cannot be missing from the other.

**3. [Rule 2 - missing handling] A bounds tick with no embed open must not log**
- **Issue:** the TS send logged every failure; Rust answers `store_embed_set_bounds:no-webview:` for each `ResizeObserver` tick that arrives before the first open or after a close, which would be a log line per tick.
- **Fix:** `run_set_bounds` treats that prefix as a quiet no-op and logs every other failure once; a test pins the prefix against `store_embed/layout.rs` so a rename there cannot silently turn the ticks into log lines.

**4. [Rule 3 - Blocking] Files beyond the plan's `files_modified` list were edited**
- The floors each deletion turned red, all measured: `bootSourceShape.test.ts`, `appShellImportGate.test.ts`, `gameDetailsImportGate.test.ts`, `diPhaseGates.test.ts`, `steamInstallPortComplete.test.ts`, `steamBridgeInstallPortComplete.test.ts`, `steamServicesPortComplete.test.ts`, `nativeSeamPortComplete.test.ts`, `portSliceGate.ts`, `ipcSchemaCoverage.test.ts`; plus `appShellState.test.ts` (its `createStoreEmbedSeam` block), `testContainment.test.ts`, `channelSchemas.ts` and `index.ts` (the deleted zod entries), `src/preload/api/storeEmbed.ts` (its header names the native manifest as the kind source), and `ipcDomainCensus.test.ts`.
- `cssTokenSweep.test.ts` reads git-tracked files, so it failed to run until the deleted files were staged; it needed no edit.

**5. [Plan baseline differs from the measured number]** The plan's task text quoted floors from an earlier tree (345, 271, 277 were right, others were not named); the install and bridge-install walks were at 1200 and fell by 1, not 2. Recorded as measured, above.

## Known failures (pre-existing at HEAD, not from this plan)

1. `cargo fmt --all --check` red on `src-tauri/src/{ipc_contract.rs,main.rs,downloads_dispatch.rs}` (Deviation 1; `deferred-items.md`).
2. `steamlaunch_dispatch::tests::steamlaunch_dispatch_delete_route_reads_the_root_the_setting_and_the_record` fails on this macOS machine (re-confirmed at this plan's HEAD: `cargo test --bin gamelib-shell` 1842 passed, 1 failed; `deferred-items.md`, item 2).

## Carry-forward

- **98-13:** the ten `RUST_STORE_EMBED_*` constants in `sidecarTransport.ts`, their `rust_dispatch.rs` arms and `meta/fixtures/store-embed-wire-args.json` (read by `main.rs` tests) have no TypeScript caller now. `tauriShellSource.test.ts` and `steamFocusRefreshWire.test.ts` still name them in prose and were left untouched, as did `diPhaseGates.test.ts`'s `OWNED_66_4` entry for the deleted seam path.
- Three comments still name deleted TS: `common/types/sidecarTransport.ts` (~2184), `frontend/components/UI/NavShell/StoreEmbedSuppressionContext.tsx` (~14) and `frontend/screens/WebView/useStoreEmbedHost.ts` (~150, ~305). They are prose only; fix them with the 98-13 sweep.
- `GAMELIB_WRITE_STORE_EMBED_GOLDEN` and the recorder are gone with the harness; the goldens are now only re-recordable by checking out `b2d01b09ce` plus the Task 1 commit. Edit a golden by hand only with the case's TS reasoning in the commit message.

## Issues Encountered

- The first replay failed because `JSON.stringify` echoes keys in insertion order while `serde_json` sorts them; the recorder now scripts malformed answers with sorted keys (`sortKeys` in the oracle test's `ok()` helper) and the goldens were re-recorded.
- `cargo clippy` on `gamelib-app` flagged `unnecessary_lazy_evaluations` and `cloned_ref_to_slice_refs`; fixed in this plan's own code (`then_some`, `std::slice::from_ref`).
- I ran `cargo test --bin gamelib-shell` twice over the whole binary (the first run's output was filtered too tightly to read the summary line); both runs gave the same result.

## Self-Check: PASSED

- Created and present: `gamelib-app/src/store_embed.rs`, `tests/golden_store_embed.rs`, `tests/fixtures/golden/store_embed/MANIFEST.json` (`count` 58, `floor` 58), `src-tauri/src/store_embed_native.rs`, this SUMMARY.
- Deleted and absent: `storeEmbedFlowRegistration.ts`, `store/storeEmbedSeam.ts`, the oracle harness (and the two flows tests and the zod fixture test).
- Commits `d4c80559f7`, `196334efaa`, `f9cd327072` are ancestors of HEAD; the manifest holds ten store-embed entries (`grep -cE` prints 10); both acceptance greps exit 1.
