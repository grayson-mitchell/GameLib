---
phase: 91-epic-legendary-runner
plan: 19
subsystem: infra
tags: [legendary, epic, rust, tauri, rustinvoke, ipc-contract, sidecar-frame, channel-parity, zod]

requires:
  - phase: 91-14
    provides: "legendary_install and legendary_update in the crate's OPS, and the legendaryProgress frame sent through EngineUi::send_to_sidecar"
  - phase: 88.2
    provides: "the shared LaunchCtx (abort table, shutdown token) and launch_dispatch::runner_host"
  - phase: 67
    provides: "the generated rustInvoke contract (gen:ipc-contract) and the renderer relay allow-list"
provides:
  - "RUST_LEGENDARY_INSTALL and RUST_LEGENDARY_UPDATE: rustInvoke channels (allow-listed, unbounded) with strict zod tuples, and the regenerated ipc_contract.rs (LegendaryInstallArgs, LegendaryUpdateArgs)"
  - "src-tauri/src/legendary_dispatch.rs: the shell's one OnceLock<Arc<LegendaryCtx>> over the launch context, built by install() in run_setup, and the two rpc arms (generated decode, arity check, fixed bad-args, runner host appended, gamelib_legendary::dispatch_sync)"
  - "the legendaryProgress shell-originated frame: strict schema in sidecarInternalSendArgs and caller 'shell' in sidecarInternalCallers"
  - "src/backend/__tests__/legendaryChannelParity.test.ts: OPS == RUST_LEGENDARY_* == RustInvokeChannel::Legendary arms, with anti-vacuity checks and a proved-red mutation"
affects: [91-20, 91.1, 93]

actuals:
  tokens: 12000
  tasks: 3
  commits: 3
plan_head_before: 80d9b78d630231e3d5adf6882e292a79607d58be
plan_head_after: 829ffb2f614d1101b8f4abaa37e047ba54f16298

tech-stack:
  added: []
  patterns:
    - "a shell dispatch module over a crate that depends on the launch context builds its ctx over launch_dispatch::launch_ctx() and waits for it: no launch context, no legendary one, every op answers not-ready"
    - "an arm's body is a _over(ctx, args, host) function: the generated decode and arity check run before the context is looked at, the host closure runs only once the context is there, so a bad or early call reads no environment"
    - "a shell test wraps the crate's scripted runner in a recording LegendaryRunner to observe what the scripted runner ignores (the host)"
    - "a schema for a frame whose listener is a later plan sits in a self-cleaning AWAITING_LISTENER list that goes red once the listener registers"

key-files:
  created:
    - src-tauri/src/legendary_dispatch.rs
    - src/backend/__tests__/legendaryChannelParity.test.ts
  modified:
    - src-tauri/Cargo.toml
    - src-tauri/Cargo.lock
    - src-tauri/src/main.rs
    - src-tauri/src/rust_dispatch.rs
    - src-tauri/src/launch_dispatch.rs
    - src-tauri/src/ipc_contract.rs
    - src/common/types/sidecarTransport.ts
    - src/common/types/ipc/rustInvoke.ts
    - src/common/types/ipc/sidecarInternal.ts
    - src/backend/sidecar/sidecarRpc.ts
    - src/backend/sidecar/__tests__/ipcSchemas/sidecarInternal.test.ts
    - src/backend/sidecar/__tests__/ipcSchemaCoverage.test.ts
    - src/backend/sidecar/__tests__/rendererAllowList.test.ts
    - src/backend/sidecar/__tests__/rustInvokeSchemas.test.ts
    - src/backend/__tests__/dialogOptionForwarding.test.ts
    - src/backend/__tests__/tauriShellSource.test.ts
    - src-tauri/crates/README.md
    - .planning/phases/91-epic-legendary-runner/deferred-items.md

key-decisions:
  - "The renderer is untouched and no native channel is registered (D-14, D-22): the two channels are sidecar-only rustInvoke, and the parity test fails if a CLI-only op ever gains a wire name or an arm before 91.1"
  - "Snap is read in one place: the layout is the snap one only when SNAP is non-empty and XDG_CONFIG_HOME is set; a snap with no XDG_CONFIG_HOME gets the plain layout, so the paths and the crate's LEGENDARY_CONFIG_PATH rule agree (the TS threw on the missing variable)"
  - "The tuples take plain strings and the crate is the authority on the values (rooted path, platform one of Win32/Windows/Mac, no leading dash): the TS LegendaryInstallPlatform includes Android and iOS and the generator has no string-length keyword"
  - "Both channels are in UNBOUNDED_RUST_CHANNELS, which lives in sidecarRpc.ts (the plan placed it in sidecarTransport.ts)"
  - "legendaryProgress carries a nullable finite number for percent, diskSpeed and downSpeed, because the crate writes a non-finite number as null"

patterns-established:
  - "Pattern: an op whose arguments cannot be checked strictly by the generated decode (it does not deny unknown fields) is refused with the fixed text by the crate once the context is there, and answers not-ready before it; neither echoes the input"
  - "Pattern: the parity test proves its own comparison by mutating an in-memory copy of the router and asserting the comparison fails"

requirements-completed: [STO-01]

coverage:
  - id: D1
    description: "legendary_install and legendary_update are rustInvoke channels reaching the Rust ops: constants, allow-list, unbounded list, strict tuples, regenerated ipc_contract.rs and one-line router arms"
    requirement: STO-01
    verification:
      - kind: unit
        ref: "pnpm check:ipc-contract; src-tauri legendary_dispatch::tests (10 passed); dialogOptionForwarding.test.ts, rustInvokeSchemas.test.ts, tauriShellSource.test.ts"
        status: pass
    human_judgment: false
  - id: D2
    description: "The shell's LegendaryCtx is built once over the launch context after the launch install; an op before the install answers <op>:not-ready; bad arguments answer the fixed <op>:bad-args before and after the install and never echo the input; the runner host is appended and taken only once the context is there"
    requirement: STO-01
    verification:
      - kind: unit
        ref: "legendary_dispatch::tests (bad_args_answer_the_fixed_text_before_and_after_install_and_never_echo, an_op_before_install_answers_not_ready, the_host_is_taken_only_once_the_context_is_there, install_over_a_scripted_runner_answers_done_and_the_runner_saw_the_host; the host test fails when the arm passes an empty host)"
        status: pass
    human_judgment: false
  - id: D3
    description: "The legendaryProgress frame has a strict shell-only schema in the crate's exact shape and the renderer relay never accepts it"
    requirement: STO-01
    verification:
      - kind: unit
        ref: "src/backend/sidecar/__tests__/ipcSchemas/sidecarInternal.test.ts (legendaryProgress: 2 valid, 15 invalid incl. runner other than legendary, extra key); rendererAllowList.test.ts (legendaryProgress is a shell-originated send channel the renderer cannot reach)"
        status: pass
    human_judgment: false
  - id: D4
    description: "The crate's OPS, the RUST_LEGENDARY_* wire names and the router arms cannot drift; every other legendary op stays CLI-only"
    requirement: STO-01
    verification:
      - kind: unit
        ref: "src/backend/__tests__/legendaryChannelParity.test.ts (8 passed, including the anti-vacuity extractors and the router-copy mutation)"
        status: pass
    human_judgment: false
  - id: D5
    description: "Live behaviour: a download-manager install reaches Rust and its progress reaches the sidecar watchdog"
    verification: []
    human_judgment: true
    rationale: "The TS callers (the D-12 shims) and the sidecar listener are 91-20; nothing in this plan sends the channels from the sidecar or hears the frame. Live proof is the phase's human UAT."

duration: 17min
completed: 2026-12-02
status: complete
---

# Phase 91 Plan 19: legendary_install and legendary_update shell channels Summary

**The Rust Epic install and update reach the shell as two sidecar-only rustInvoke channels through a generated contract, one legendary context over the shared launch context, a strict shell-only `legendaryProgress` frame, and a parity test that holds the crate's op list, the wire names and the router arms together.**

## Performance

- **Duration:** 17 min
- **Started:** 2026-12-02T04:32:00Z
- **Completed:** 2026-12-02T04:49:00Z
- **Tasks:** 3 (one tracer, two auto)
- **Files modified:** 20 (2 created)

## Accomplishments

- `legendary_install` and `legendary_update` go from a TS `requestRustInvoke` call to `gamelib_legendary::dispatch_sync` and back: `RUST_LEGENDARY_*` constants in the allow-list and the unbounded list, strict zod tuples, `pnpm gen:ipc-contract` output committed (`LegendaryInstallArgs`, `LegendaryUpdateArgs`), and one-line arms in `rust_dispatch.rs`.
- `legendary_dispatch.rs` builds the one `LegendaryCtx` over `launch_dispatch::launch_ctx()` (so the TS abort registry's forward to `launch_runner_abort` ends a Rust legendary run), derives the paths from the engine paths, and appends `launch_dispatch::runner_host()` per call. 10 shell tests, including a scripted install that answers `{ status: 'done' }` and a recording runner that proves the host was appended.
- The `legendaryProgress` frame is declared strictly and as `shell`-only; the renderer relay allow-list tests pin that the renderer cannot reach it.
- `legendaryChannelParity.test.ts` asserts OPS == wire names == arms, OPS and CLI_ONLY_OPS sorted and disjoint, no CLI-only op with a wire name or arm, every wire name on the allow-list and the unbounded list, and fails when an arm is dropped from a router copy.

## Task Commits

1. **Task 1: Tracer, legendary_install from the generated channel through the shell arm to the crate op and back** - `e10a1634c` (feat). The tracer gate (`<verify>` automated-only, end-of-phase mode) was re-run end to end before expansion: `check:ipc-contract`, `cargo test --bin gamelib-shell` (1075 passed), the Jest channel suites and prettier all green. Tracer verified end-to-end, expanding.
2. **Task 2: The legendaryProgress shell-originated frame schema** - `5f4628d98` (feat)
3. **Task 3: The channel parity test and the README crate entry** - `829ffb2f6` (test)

**Plan metadata:** the docs commit that follows this SUMMARY.

## Files Created/Modified

- `src-tauri/src/legendary_dispatch.rs` - the OnceLock ctx, `install()`, `build_ctx`, `snap_config_home`, `rpc_legendary_install[_over]`, `rpc_legendary_update[_over]`, and the 10 tests.
- `src-tauri/src/{main,rust_dispatch,launch_dispatch}.rs` - the module and `install` call in `run_setup`, the two arms, `runner_host` made `pub(crate)`.
- `src-tauri/src/ipc_contract.rs` - regenerated, never hand-merged (+40 lines).
- `src-tauri/Cargo.{toml,lock}` - `gamelib-legendary` as a dependency, and as a dev-dependency with `features = ["testing"]` (the scripted runner and the golden seeds).
- `src/common/types/sidecarTransport.ts`, `ipc/rustInvoke.ts` - the constants, the channel-list entries and the tuples.
- `src/common/types/ipc/sidecarInternal.ts` - the `legendaryProgress` schema, send-args entry and caller entry.
- `src/backend/sidecar/sidecarRpc.ts` - the two channels in `UNBOUNDED_RUST_CHANNELS`, with the twenty-ninth rationale paragraph.
- `src/backend/__tests__/legendaryChannelParity.test.ts` - the parity test.
- Tests that count or enumerate channels follow the additions: `tauriShellSource`, `rustInvokeSchemas`, `dialogOptionForwarding`, `sidecarInternal`, `rendererAllowList`, `ipcSchemaCoverage`.

## Decisions Made

See `key-decisions` above. In short: sidecar-only channels with no native channel (D-14, D-22); one place reads the snap fact; the crate, not the zod tuple, is the value authority; both channels unbounded; the progress frame's three speeds are nullable.

## Deviations from Plan

### Auto-fixed Issues

**1. [Rule 3 - Blocking] `UNBOUNDED_RUST_CHANNELS` is in `sidecarRpc.ts`, not `sidecarTransport.ts`**
- **Found during:** Task 1
- **Issue:** The plan lists the unbounded list among `sidecarTransport.ts`'s contents; it is a const in `src/backend/sidecar/sidecarRpc.ts`, and `dialogOptionForwarding.test.ts` pins its exact membership.
- **Fix:** Added the two channels (import, list entry, rationale paragraph) in `sidecarRpc.ts` and to the test's `EXPECTED` set.
- **Files modified:** `src/backend/sidecar/sidecarRpc.ts`, `src/backend/__tests__/dialogOptionForwarding.test.ts`
- **Committed in:** `e10a1634c`

**2. [Rule 3 - Blocking] Count and enumeration tests for the new channels**
- **Found during:** Task 1
- **Issue:** `tauriShellSource.test.ts` (225 one-line arms; the set of new arms) and `rustInvokeSchemas.test.ts` (225 channels) went red on the two additions.
- **Fix:** Updated the counts with the phase's own comment convention and added the two arm names with their PROVEN note.
- **Files modified:** `src/backend/__tests__/tauriShellSource.test.ts`, `src/backend/sidecar/__tests__/rustInvokeSchemas.test.ts`
- **Committed in:** `e10a1634c`

**3. [Rule 3 - Blocking] `ipcSchemaCoverage.test.ts` rejects a schema with no registered listener**
- **Found during:** Task 2
- **Issue:** "every channelSchemas key is registered or declared" fails for `legendaryProgress` until 91-20 registers its listener, which the plan assigns to 91-20.
- **Fix:** A one-entry `AWAITING_LISTENER` list in the test, with a companion test that fails once the channel is registered, so 91-20 must delete the entry. 91-20 does not need to touch anything else here.
- **Files modified:** `src/backend/sidecar/__tests__/ipcSchemaCoverage.test.ts`
- **Committed in:** `5f4628d98`

**4. [Rule 2 - Missing critical] Renderer-unreachability pin for the new frame (T-91-44)**
- **Found during:** Task 2
- **Issue:** The threat register asks that a renderer-forged `legendaryProgress` is refused; the existing allow-list tests name only `runnerOutput` and `runnerSpawned`.
- **Fix:** `legendaryProgress` added to the shell-only exclusion list and a dedicated test that it is a `shell` `send` channel absent from the allow-list and the preload.
- **Files modified:** `src/backend/sidecar/__tests__/rendererAllowList.test.ts`
- **Committed in:** `5f4628d98`

**5. [Rule 3 - Blocking] The plan's `cargo fmt --check` and `cargo clippy -D warnings` cannot be green at HEAD**
- **Found during:** Task 1 verify
- **Issue:** The generated `ipc_contract.rs` is not rustfmt style (209 hunks before this plan; CI has no `cargo fmt` step), and `-D warnings` fails on 12 warnings in files this plan did not touch. Running `cargo fmt` over the crate rewrites the generated file and turns `check:ipc-contract` red (it did once; regenerated).
- **Fix:** Verified this plan's own files with `rustfmt --check --edition 2021 src/legendary_dispatch.rs src/rust_dispatch.rs` and `cargo clippy --bin gamelib-shell --tests` (no `legendary_dispatch` finding). Logged in `deferred-items.md`.
- **Files modified:** `.planning/phases/91-epic-legendary-runner/deferred-items.md`
- **Committed in:** the docs commit

**6. [Rule 1 - Plan fact] Unknown keys are refused by the crate, not the generated decode**
- **Found during:** Task 1 tests
- **Issue:** The plan says bad arguments answer the fixed text "before and after an install". The generated `from_args` does not deny unknown fields, so an unknown key reaches the crate's strict decode and, before the install, answers `<op>:not-ready`.
- **Fix:** The before-and-after test covers what the generated decode rejects (no argument, a non-object, a missing or mistyped field, two arguments); unknown keys, options-looking names and refused platforms are asserted to answer `<op>:bad-args` once the context is there. Nothing echoes the input in any case.
- **Files modified:** `src-tauri/src/legendary_dispatch.rs`
- **Committed in:** `e10a1634c`

**7. [Rule 1 - Plan fact] The README already listed `gamelib-legendary`**
- **Found during:** Task 3
- **Issue:** `grep -c gamelib-legendary src-tauri/crates/README.md` was already 2 (section 1 and the section 8 `-p` list), not 0.
- **Fix:** No new crate entry; one sentence each added naming the two channels and the parity test (section 1) and pointing to the `-p` entries (section 8). The count is now 3.
- **Files modified:** `src-tauri/crates/README.md`
- **Committed in:** `829ffb2f6`

---

**Total deviations:** 7 (4 Rule 3, 1 Rule 2, 2 Rule 1 against plan facts). **Impact:** none on the plan's goal; four are the tests that pin the surfaces it extends, one is a missing threat-model pin, two correct facts the plan assumed.

## Issues Encountered

- A fresh worktree could not build the shell: tauri-build wants the sidecar binary and the bundle resources to exist. Gitignored zero-byte placeholders (`src-tauri/binaries/gamelib-sidecar-aarch64-apple-darwin`, `build/changelog.json`, `build/webviewPreload.js`, `build/icon.png`, `build/bin/...`) were enough for `cargo test --bin gamelib-shell`; nothing is committed and the shell's own tests spawn no real sidecar. The next executor in this worktree will find them.
- A Jest backend run shows two suites failing that fail without this plan too (`iconGeometry.oracle.test.ts`, `valveClient.test.ts`; already in `deferred-items.md`).

## Known Stubs

None. `legendaryProgress` has no listener until 91-20 by design (see deviation 3); that is a planned seam, not a stub, and the coverage test enforces its removal.

## Threat Flags

None beyond the plan's threat model: T-91-42 (the channels are sidecar-only; no native channel), T-91-43 (generated decode, fixed `bad-args`, no argument formatted into a line, asserted by test), T-91-44 (`'shell'` caller plus a strict schema, asserted) mitigated; T-91-SC no new package (an in-repo crate).

## Next Phase Readiness

91-20 can send `legendary_install` and `legendary_update` with `requestRustInvoke(RUST_LEGENDARY_INSTALL, [{ appName, path, sdlList?, platformToInstall }])` and `(RUST_LEGENDARY_UPDATE, [{ appName }])`, and must register `registerLegendaryProgressListener` against the `legendaryProgress` schema and delete the `AWAITING_LISTENER` entry in `ipcSchemaCoverage.test.ts` (it goes red otherwise). A `platformToInstall` of Android or iOS (the TS type allows them) answers `legendary_install:bad-args`. The Rust arms answer `{ status }` as the crate does; the shim maps `Err` texts.

## Self-Check: PASSED

- Files `src-tauri/src/legendary_dispatch.rs` and `src/backend/__tests__/legendaryChannelParity.test.ts` exist.
- Commits `e10a1634c`, `5f4628d98`, `829ffb2f6` are ancestors of HEAD.
- `pnpm check:ipc-contract`, `cargo test --bin gamelib-shell` (1075 passed, 10 of them `legendary_dispatch_`), the six channel and schema Jest suites, `pnpm codecheck`, eslint over the changed TS and prettier over every prettier-visible path pass; `rustfmt --check` is clean on the new Rust file.
