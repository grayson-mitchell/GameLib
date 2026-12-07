---
phase: 94-humble-bundle-and-shortcuts
plan: 28
subsystem: backend
tags: [rust, humble, native-handlers, arg-decode, d-16, d-24, humbleSignInChanged, zod, ipc, unregistered]
status: complete

requires:
  - phase: 94-humble-bundle-and-shortcuts
    provides: 94-13..94-27 the gamelib-humble ops (sync, keys, overrides, redeem, login, disconnect, probe, health, user details) and the humbleSignInChanged frame the crate sends (94-27)
provides:
  - "gamelib-humble: RENDERER_CHANNELS, RendererArgs and renderer_channel() (pub) - the 17 renderer channels (15 invokes + humbleDisconnect and humbleStopLogin sends) with a serde decode of exactly the args the zod schemas accept"
  - "src-tauri/src/humble_dispatch.rs: 17 native handlers, each decoding its args and calling gamelib_humble::dispatch on the blocking pool; unregistered (no manifest entry, no router insert) with #[cfg_attr(not(test), allow(dead_code))] naming 94-29"
  - "tests/native_args.rs: accept and reject vectors for all 17 channels, cross-checked against the zod files and OPS"
  - "sidecarInternalSendArgs.humbleSignInChanged: {isLoggedIn: boolean, note: 'signedIn' | 'signedOut' | null} frame schema, with a rejection test"
  - "src/backend/humble/signInFrames.ts: registerHumbleSignInChangedListener, an idle listener applying noteSignInSucceeded/noteSignedOut('humble')"
affects: [94-29, 94-32]

requirements-completed: []  # SVC-04 spans the phase; left Pending per the dispatch

actuals:
  tokens: 12363
  tasks: 2
  commits: 3

plan_head_before: 2088b97accd061e125645d546f84cddd71468d85
plan_head_after: 47a1c175c

coverage:
  - id: C1
    description: "Every remaining Humble renderer channel has a Rust native handler ready before the switch (15 invokes and the humbleDisconnect and humbleStopLogin sends); each decodes exactly the args the zod schemas accept, rejects anything else with a fixed word that never echoes input, and calls the 94-13..94-27 op on the blocking pool"
    requirement: SVC-04
    verification:
      - kind: unit
        ref: "cd src-tauri && cargo test -p gamelib-humble --test native_args (6 tests; all 17 channels with an accept vector and at least two reject vectors, cross-checked against common/types/ipc/humble.ts, humbleLogin.ts and OPS)"
        status: pass
      - kind: unit
        ref: "cd src-tauri && cargo test --bin gamelib-shell humble (171 tests, including the tracer fresh-sync handler test)"
        status: pass
    human_judgment: false
  - id: C2
    description: "The handlers are unregistered: no manifest entry and no router insert, so no channel has two owners until 94-29"
    requirement: SVC-04
    verification:
      - kind: unit
        ref: "manifest humble slice count unchanged at 2; jest nativeChannelOwnership.test.ts passes with the TS handlers present (src/backend/sidecar suites)"
        status: pass
    human_judgment: false
  - id: C3
    description: "D-24: sidecarInternalSendArgs.humbleSignInChanged validates {isLoggedIn, note} and a malformed frame is rejected; the frame has a registered idle owner so the schema coverage test holds"
    requirement: SVC-04
    verification:
      - kind: unit
        ref: "jest src/backend/sidecar/__tests__/ipcSchemas/sidecarInternal.test.ts and src/backend/humble/__tests__/signInFrames.test.ts (134 suites, 4879 tests over src/backend/humble, src/backend/sidecar, src/common/types/ipc)"
        status: pass
    human_judgment: false

duration: about 1h 15m wall clock, across a human-action checkpoint
completed: 2026-12-07
---

# Phase 94 Plan 28: The Humble native handlers and the sign-in frame schema Summary

**All 17 remaining Humble renderer channels now have an unregistered Rust native handler whose serde decode is proven against the zod schemas' accept and reject vectors, and the humbleSignInChanged frame the crate sends has a validated schema and an idle TypeScript owner, so 94-29 is left with registration, deletion and wiring only.**

## Performance

- **Duration:** about 1h 15m wall clock, across a pre-commit-hook checkpoint
- **Tasks:** 2 of 2 (task 2 as a red and a green commit)
- **Files:** 2 created, 7 modified

## Accomplishments

- **Handlers (tracer).** `gamelib-humble` exports `RENDERER_CHANNELS`, `RendererArgs` and `renderer_channel()`: for each of the 17 channels, the decode of its args into the op's input. `humble_dispatch.rs` has 17 handlers (15 invokes, plus the `humbleDisconnect` and `humbleStopLogin` sends) that decode, then run the op through `gamelib_humble::dispatch` on the blocking pool. The tracer is a fresh-sync handler test through the whole path.
- **Decode proof.** `native_args.rs` carries an accept vector and at least two reject vectors per channel (wrong arity, wrong type, extra argument, empty id where the zod schema refuses it) and cross-checks the channel list against the zod files and `OPS`, so the manifest vectors 94-29 writes and the Rust decode cannot disagree at the switch.
- **Unregistered.** No manifest entry and no router insert; the manifest humble slice count is still 2. The handlers carry `#[cfg_attr(not(test), allow(dead_code))]` and a comment naming 94-29.
- **Frame schema.** `sidecarInternalSendArgs.humbleSignInChanged` validates `{ isLoggedIn: boolean, note: 'signedIn' | 'signedOut' | null }`; malformed frames are rejected (the red commit `d0c3b9733` failed first).
- **Idle listener.** `registerHumbleSignInChangedListener` (new `signInFrames.ts`, registered in `handlers.ts`) gives the frame a registered owner, applying `noteSignInSucceeded('humble')` or `noteSignedOut('humble')` per the note.

## Task Commits

1. **Task 1 (tracer): the 17 handlers and their arg decode** - `9480c1040` (feat)
2. **Task 2 red: the frame schema cases** - `d0c3b9733` (test)
3. **Task 2 green: the schema, the idle listener and its wiring** - `47a1c175c` (feat)

Tracer feedback gate: `cargo test -p gamelib-humble --test native_args` and the shell humble run passed before the schema task began.

## Deviations from Plan

### Auto-fixed Issues

**1. [Rule 1 - Bug] The invoke handlers reject with the router's invalid-args shape, not `<channel>:bad-args`**
- **Found during:** Task 1
- **Issue:** the plan's fixed word `<channel>:bad-args` fails the router's `native_manifest_vectors_valid_accept_invalid_reject` test, which requires `IPC_INVALID_ARGS_MARKER` plus a JSON tail.
- **Fix:** the handlers reject with `invalid_args(channel, [path], [code])`; `<op>:bad-args` stays as the crate op's own second layer. Still a fixed word that never echoes input.
- **Files modified:** `src-tauri/src/humble_dispatch.rs`, `src-tauri/crates/gamelib-humble/src/lib.rs`
- **Commit:** `9480c1040`

**2. [Rule 3 - Blocking] A dev-dependency on gamelib-humble with the testing feature**
- **Issue:** the shell tests need `Replay` and `ActionReplay`, which are behind `testing`.
- **Fix:** `gamelib-humble = { path, features = ["testing"] }` under dev-dependencies in `src-tauri/Cargo.toml`. `Cargo.lock` is unchanged.
- **Commit:** `9480c1040`

**3. [Rule 3 - Blocking] A minimal idle listener for the new frame**
- **Issue:** `ipcSchemaCoverage.test.ts` requires every `sidecarInternalSendArgs` entry to have a registered owner, so a schema with no listener failed the suite.
- **Fix:** `registerHumbleSignInChangedListener` in `src/backend/humble/signInFrames.ts`, registered in `handlers.ts`. It applies only the two sign-in notes. Nothing sends the frame until 94-29; 94-29 should adopt or extend it.
- **Commit:** `47a1c175c`

**4. [Rule 1 - Bug] A hard-coded channel count in the sidecarInternal test**
- The test asserted 15 channels; the new entry makes it 16. Updated in `sidecarInternal.test.ts` (`47a1c175c`).

**5. [Acceptance note] `humbleSignInChanged` appears 3 times in `sidecarInternal.ts`, not once**
- The args entry, the shell-caller map entry and a comment. All three are intended.

### Process deviations

- **Human-action checkpoint.** The GREEN commit was blocked by the pre-commit IPC-contract check, which read a stray rustfmt diff in `src-tauri/src/ipc_contract.rs` (someone else's uncommitted work, not part of this plan). The user discarded that diff, and the staged GREEN work was committed with hooks on; the contract check then reported up to date.
- **Verify commands.** `cargo clippy --bin gamelib-shell -- -D warnings` still fails on the 12 findings in files this plan did not touch (none in `humble_dispatch.rs`); `cargo clippy -p gamelib-humble --all-targets -- -D warnings` and `cargo fmt -p gamelib-humble --check` are clean. `pnpm codecheck` and the scoped `npx prettier --check` over the TypeScript files written are clean; prettier has no parser for `.rs`.

## Authentication Gates

None.

## Known Stubs

None. The handlers are unregistered by design (94-29), not stubs.

## Threat Flags

None. The handlers add no new surface until 94-29 registers them; the decode rejects extra and mistyped args and never echoes input, and the frame carries only `isLoggedIn` and a note.

## Carry-forward

- **94-29 slice assignment:** the send handlers `humbleDisconnect` and `humbleStopLogin` use `dispatch_sync` on the slice's FIFO send worker, so a `humbleDisconnect` can block a following `humbleStopLogin` behind the webview wipe. Consider this when assigning slices.
- **94-29:** adopt or extend `registerHumbleSignInChangedListener`; register the 17 handlers with their manifest vectors (the ones in `native_args.rs`) and delete the TS registrations in the one commit.
- The tracer fresh-sync shell test uses the real `SystemClock` (about 30 s of the shell humble run).

## Self-Check: PASSED

Verified after writing: the files named above exist, and `9480c1040`, `d0c3b9733` and `47a1c175c` are ancestors of HEAD.
