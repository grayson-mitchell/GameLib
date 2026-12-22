---
phase: 98-shell-cutover
plan: 09
subsystem: ipc
tags: [native-router, connectivity, online-monitor, gamelib-app, app-shell, rust, tauri, sidecar-cutover, mirror]
status: complete

requires:
  - phase: 98-shell-cutover
    provides: 98-04's pure connectivity Monitor in gamelib-app (22 goldens recorded from the TS); 98-01's NativeHost seam; the floors 98-08 left (341 / 1197 / 1198 / 1091 / 266 / 265 / 272 and the census rows) that this plan lowers
provides:
  - Rust owns connectivity end to end (src-tauri/src/connectivity_native.rs): the pure Monitor driven by reqwest probe rounds, the 5 s step countdown, the 15 s offline watch over the steambridge fresh check, and the renderer claims
  - the three renderer channels answered by the Rust router on the app-shell slice
  - the sidecar online monitor reduced to a read-only mirror of the Rust owner (seed plus frames), so every remaining TS reader (isOnline, runOnceWhenOnline, onConnectivityChange, getConnectivityStatus, recheckConnectivity) is unchanged
  - the Rust owner sets the engine's online flag, the sign-in owner's edge and the download-queue and GOG edges in process, so the sidecar writes nothing to engine_set_online any more
affects: [98-13, 98.5]

channels_made_native:
  invoke: [get-connectivity-status]
  send: [connectivity-changed, set-connectivity-online]

new_rust_invoke_channels:
  - name: connectivity_status
    constant: RUST_CONNECTIVITY_STATUS
    args: "[]"
    reply: "{ status, retryIn, epoch, seq }"
    caller: "src/backend/online_monitor.ts, the mirror's boot seed"
    retire: "Phase 98.5 (deleted with the mirror)"
  - name: connectivity_recheck
    constant: RUST_CONNECTIVITY_RECHECK
    args: "[reason, finding] (two words of 1 to 128 bytes)"
    reply: "null"
    caller: "src/backend/online_monitor.ts recheckConnectivity, fired by connectivityNow.ts"
    retire: "Phase 98.5 (deleted with the mirror)"

new_sidecar_frame:
  - name: connectivityMirror
    schema: "strictObject { status: offline|check-online|online, retryIn: int >= 0, epoch: string 1..128, seq: int >= 0 }, in sidecarInternalSendArgs, caller 'shell'"
    sender: "connectivity_native.rs, one frame per publish, through engine_dispatch::send_frame_to_sidecar"
    retire: "Phase 98.5 (deleted with the mirror)"

left_for_98_13:
  - "RUST_ENGINE_SET_ONLINE ('engine_set_online') and its arm rpc_engine_set_online now have NO TS caller (the setEngineOnline shim and the boot's write-through listener are deleted). The arm stays alive because connectivity_native.rs calls engine_dispatch::rpc_engine_set_online in process; 98-13 deletes the rustInvoke channel, its constant, its zod entry and its tauriShellSource pin (the pin comment already says so)."

files_deleted:
  - src/backend/enginewine/engineOnline.ts
  - src/backend/testUtils/onlineMonitorOracle/harness.ts
  - src/backend/testUtils/onlineMonitorOracle/__tests__/onlineMonitorOracle.test.ts
  - src/common/types/ipc/mainProcess.ts

case_count: 22
deltas: 0

actuals:
  tokens: 60000
  tasks: 3
  commits: 3
commits: 3
plan_head_before: 90b9850909159671130ced7a10f6cbd1538979f9
plan_head_after: 86b632f01049dcc3faf893d29d6024af64af7e53

tech-stack:
  added: []
  patterns:
    - "A pure state machine in a Tauri-free crate (gamelib-app Monitor, replayed against goldens) is driven by a thin shell owner: effects become tokio tasks behind two injected ports (ProbePort for the network, Sinks for everything the owner tells the rest of the shell), so the whole owner is tested under paused time with no AppHandle"
    - "A round task holds a gamelib_core shutdown registrant only while in flight and selects on the token; the retry tick and watch tasks select on the token and hold nothing (Rust shutdown contract halves 2 and 4)"
    - "A sidecar mirror of Rust-owned state: a seed rustInvoke at start plus one-way frames carrying (epoch, seq); the mirror applies a frame only when newer within its epoch and a new epoch resets the order"

key-files:
  created:
    - src-tauri/src/connectivity_native.rs
  modified:
    - src-tauri/src/native_router.rs
    - src-tauri/src/main.rs
    - src-tauri/src/sidecar.rs
    - src-tauri/src/rust_dispatch.rs
    - src-tauri/src/signin_dispatch.rs
    - src-tauri/src/ipc_contract.rs
    - src/backend/online_monitor.ts
    - src/backend/sidecar/bootstrap.ts
    - src/common/types/ipc/nativeChannels.json
    - src/common/types/ipc/native.ts
    - src/common/types/ipc/rustInvoke.ts
    - src/common/types/ipc/sidecarInternal.ts
    - src/common/types/sidecarTransport.ts
    - meta/genIpcContract.ts

key-decisions:
  - "The generator's one-owner gate narrowed: a `push` entry (backend to renderer, typing only, never parsed) is not an inbound owner, so it may share a native channel's name. Needed because `connectivity-changed` is both the renderer's Rust-owned send and the push the Rust owner makes. Inbound entries and colliding pushes still throw; the narrowing is pinned by a new genIpcContract test and mirrored in nativeChannelOwnership (2), nativeSeamPortComplete and rendererAllowList."
  - "The owner publishes to the renderer and the sidecar mirror from the same Effect::Publish, in the same lock, so the mirror's frame order is the renderer's push order."
  - "The mirror emits its callbacks on a change of status only (a publish inside one status, the countdown, is not a change), which is what the TS emitter did."
  - "The mirror's recheckConnectivity forwards only while it reads online (Rust ignores the call at any other status), fire and forget, a failed delivery logged once."
  - "RUST_CONNECTIVITY_RECHECK's two words are bounded by a zod refine (1 to 128 bytes), not min/max: the JSON-schema generator rejects minLength and maxLength; Rust decodes and bounds them again."
  - "Every Rust fresh check is fail-open: a broken or panicking check logs one line and leaves the status online (FreshCheckFailed), never offline."
  - "The check runs in its own spawned task so a panic reads as a failed check and the watch never stays in flight."

requirements-completed: []

metrics:
  duration: one session, three tasks
  completed: 2026-12-18
---

# Phase 98 Plan 09: Rust owns connectivity Summary

**The online monitor's probing, retry countdown, 15 s offline watch and renderer channels moved to Rust (`connectivity_native.rs` over the 98-04 pure machine), and the sidecar's monitor became a read-only mirror fed by a seed call and `connectivityMirror` frames.**

## What was built

- **Task 1 (tracer), `aa3b209d05`.** `ConnectivityOwner` drives `gamelib_app::connectivity::Monitor`. Probe rounds race the four `PROBE_URLS` over reqwest (HEAD, no redirects, 10 s per request, any HTTP status counts); a failed round counts down 5, 4, 3, 2, 1, 0 and starts the next with a step of 5 s more. Each publish goes to the renderer (`connectivity-changed`) and to the sidecar (`connectivityMirror`), and each status change reaches the sign-in owner, the engine's online flag, the download queue and GOG, in process. The three renderer channels are native on the app-shell slice; the `sidecar.rs` `connectivity-changed` sniff is gone; the `mainProcess` schema table is deleted. Tests: 11 in `connectivity_native` (first round answered, last push as the get answer, renderer claims, manifest words, countdown, 10 s timeout, cancelled round, shutdown releasing the registrant and stopping the countdown, helper words, rpc arms).
- **Task 2, `ad1212971d`.** `Event::WatchTick` every 15 s (first beat a full interval after start) runs `check_with_shutdown(..., "periodic watch", &shutdown)` over `ProdConnectivity` and feeds `FreshCheckDone` or `FreshCheckFailed`; the machine ignores a beat while a check is in flight or the status is not online. `connectivity_recheck` (`[reason, finding]`) feeds `Event::Recheck`; the TS mirror's `recheckConnectivity` forwards it. Rust-invoke arms 298 to 299 with a PROVEN comment. 10 new Rust tests (21 total in the module).
- **Task 3, `86b632f010`.** `enginewine/engineOnline.ts` (`setEngineOnline`) deleted with its schedule row and survivor row; the boot's write-through listener is gone. The oracle harness and its test were deleted in Task 1 (see Deviations). Fourteen walk floors, the 66.1/66.3 gates, moduleStateCensus, `DEFAULT_MIN_BACKEND_FILES`, `portSliceGate`, the engine-wine survivor counts and `PHASE_97_ROWS_FLOOR` lowered to the exactly measured counts.

## Measured numbers (re-measured at HEAD; the plan's baselines were stale)

| Gate | Was | Now | Cause |
| --- | --- | --- | --- |
| 14 walk floors (9 ShimSchedule, nativeChannelOwnership, 4 routers) | 341 | 339 | oracle harness (341 to 340, Task 1), engineOnline.ts (340 to 339, Task 3) |
| nativeSeamPortComplete SCANNED_FILES_FLOOR | 1197 | 1195 | same |
| steamBridgeInstall / steamInstall SCANNED_FILES_FLOOR | 1198 | 1196 | same |
| steamServicesPortComplete SCANNED_FILES_FLOOR | 1091 | 1088 | oracle (2) + mainProcess.ts (Task 1, 1091 to 1089) + engineOnline.ts (1089 to 1088) |
| diPhaseGates 66.1 / 66.3 nonTestSources | 265 | 264 | engineOnline.ts |
| moduleStateCensus BACKEND_FILES_FLOOR / DEFAULT_MIN_BACKEND_FILES | 266 | 265 | engineOnline.ts |
| portSliceGate BACKEND_FILES_FLOOR | 272 | 271 | engineOnline.ts |
| engineWine survivors: rows / channel calls / files naming a constant | 42 / 25 / 11 | 41 / 24 / 10 | setEngineOnline |
| PHASE_97_ROWS_FLOOR | 241 | 240 | the setEngineOnline schedule row |
| Rust-invoke arms (tauriShellSource) | 297 | 299 | connectivity_status, connectivity_recheck (plan said 298 to 299 for the recheck alone) |
| RUST_INVOKE_CHANNELS | 297 | 299 | same |
| sidecarInternal channels | 19 | 20 | connectivityMirror |
| ipcDomainCensus NO_REGISTRATION_OWNER | 76 | 72 | three native channels leave (-3) and the FrontendMessages push entry leaves with them (-1); the plan expected 73 |
| onlineMonitorWiring.test.ts jest.mock ceiling | 2 | 1 | the rewritten wiring test |

Verification: `pnpm codecheck` clean; `pnpm check:ipc-contract` up to date; `pnpm backend-di-ceilings` PASS; `pnpm find-deadcode` PASS; `pnpm build:sidecar` and `pnpm smoke:sidecar` PASS (exit 0 on stdin EOF); `cargo test -p gamelib-app` all pass; clippy ratchet PASS (darwin, 1.99.1); jest over `src/backend` and `meta` has no failure; prettier clean on every written path the formatter sees.

## Deviations from Plan

**1. [Rule 3 - Blocking] Generator one-owner gate narrowed.** `connectivity-changed` is both a native renderer send and a push the owner makes; the generator threw "two owners". `assertSingleOwner` now skips `kind: 'push'` entries; the mirrored assertions in `nativeChannelOwnership` (2), `nativeSeamPortComplete` (no zod key survives) and `rendererAllowList` (push-only never opens the renderer direction) carry the same exemption, each dated. Inbound entries and colliding pushes still fail. New test in `genIpcContract.test.ts`.

**2. [Rule 3 - Blocking] Oracle harness deleted in Task 1, not Task 3.** The rewritten mirror no longer has the old `OnlineMonitorDeps` (`clock`), so the oracle harness stopped type-checking and `pnpm codecheck` failed. It and its test went in Task 1, with the floors it moved lowered in that commit; the goldens and MANIFEST stay in the gamelib-app crate (the Rust replay is the only gate).

**3. [Rule 1 - Bug] The write-through listener was removed in Task 3, not Task 1.** Task 1 first removed it, which left `enginewine/engineOnline.ts` importer-less and failed the schedule's "every row is imported by exactly its listed callers". It was restored as a redundant echo for Task 1's commit (same values, same order as Rust's in-process write) and deleted with the shim in Task 3, as planned.

**4. [Rule 3 - Blocking] `mainProcess.ts` deleted.** With its three channels native it became an empty table; its import and use in `channelSchemas.ts` and `index.ts`, and its table in `mainWindowTestStubs.test.ts`, were removed with it. Not in the plan's list; no behaviour change.

**5. [Rule 3 - Blocking] The ipcDomainCensus count is 72, not the plan's 73,** and the push entry `FrontendMessages:connectivity-changed` leaves the owner-less table with the three native names (the computed set excludes every manifest name whichever direction declares it).

**6. [Rule 3 - Blocking] `connectivity_recheck`'s bound is a zod refine,** not `.min(1).max(128)`: the JSON-schema generator accepts neither `minLength` nor `maxLength`.

**7. appShellFlows test replaced.** The old test asserted one `set-connectivity-online` listener registered by the sidecar; it now asserts there is none, because the Rust router answers the renderer send.

## Pre-existing failures (verified, not fixed)

- `cargo fmt --all` is red on `ipc_contract.rs` (generated, must not be formatted), `main.rs` and `downloads_dispatch.rs`; my own Rust files pass `rustfmt --check --edition 2021`.
- `steamlaunch_dispatch::tests::steamlaunch_dispatch_delete_route_reads_the_root_the_setting_and_the_record` fails on macOS. The whole-binary run was `1883 passed; 1 failed; 2 ignored`, and that one is the failure.
- Left alone as instructed: `classifyFolderTarget`, `isLaunchableBundle` and `OPEN_PATH_BUNDLE_EXTENSIONS` in `src/backend/sidecar/openPolicy.ts`, and the `filesOracle/harness.ts: 1` ceiling in `sidecar-tests-flows-2.json`.

## Threat Flags

None new. The renderer sends are validated by the router before the owner sees them (three status words, no args); the recheck arm refuses anything but two bounded strings; no value of either is ever logged in an error.

## Decisions for the record (STATE bookkeeping was withheld by the operator)

1. The generator's one-owner gate skips `push` entries (deviation 1).
2. Publish fan-out (renderer and mirror frame) happens inside the one effect, under the one lock, so order is shared.
3. The mirror's callbacks fire on status change only; a countdown publish is not a change.
4. `recheckConnectivity` in the mirror forwards only while online and logs a failure once.
5. A fresh check that fails or panics is `FreshCheckFailed`: fail open, never offline.
6. `RUST_ENGINE_SET_ONLINE` stays as a rustInvoke arm with no TS caller for 98-13 to delete.

## Session note

Plan 98-09 executed sequentially on `phase/98-shell-cutover` in the linked phase worktree. Three task commits (`aa3b209d05`, `ad1212971d`, `86b632f010`) plus this summary and the state and roadmap commit. Nothing was run in the main checkout. Next: plan 98-10 per the roadmap. Retire list for 98.5: `connectivity_status`, `connectivity_recheck`, `connectivityMirror` and `online_monitor.ts`. Retire list for 98-13: `engine_set_online`.

## Self-Check: PASSED

Created files and commits verified present (see below).
