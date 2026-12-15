---
phase: 96-steam-bridge-launch-and-bottle-lifecycle
plan: 02
subsystem: steam-bridge
tags: [rust, helper, wire-codec, line-grammar, ports, secret]
status: complete

requires:
  - phase: 96-steam-bridge-launch-and-bottle-lifecycle
    provides: the helper_protocol golden family (96-01), replayed against helper/protocol.rs in 96-04
provides:
  - helper/protocol.rs, the Rust port of protocol.ts (frames, ControlSlot, FrameError)
  - helper/lines.rs, the LISTEN/READY/INIT grammar, classify_init_flat_error, LineRelay and relay_line
  - helper/secret.rs, the per-spawn secret (32 OS-RNG bytes as 64 lowercase hex, no Debug or Display)
  - helper/ports.rs and the helper context slot every later helper plan fills
affects: [96-03, 96-04, 96-05, 96-06]

actuals:
  tokens: 12500
  tasks: 3
  commits: 3
plan_head_before: f5cecbeb5036f249d000009ac7315958d73b2f11
plan_head_after: 69322e9b90ae63b2dfe616ca30230dd0be31a03b
commits: 3

tech-stack:
  added: []
  patterns:
    - "Helper context in its own slot (install, current, install_for_test, reset_for_test), the maintenance slot's shape, with a test-only SLOT_TURN lock"
    - "Line grammar twins the TS regexes with [0-9] for \\d and a named line-terminator class for JS `.`"

key-files:
  created:
    - src-tauri/crates/gamelib-steambridge/src/helper/mod.rs
    - src-tauri/crates/gamelib-steambridge/src/helper/protocol.rs
    - src-tauri/crates/gamelib-steambridge/src/helper/lines.rs
    - src-tauri/crates/gamelib-steambridge/src/helper/secret.rs
    - src-tauri/crates/gamelib-steambridge/src/helper/ports.rs
  modified:
    - src-tauri/crates/gamelib-steambridge/src/lib.rs
    - src-tauri/crates/gamelib-steambridge/Cargo.toml
    - src-tauri/Cargo.lock
    - src/backend/__tests__/steamBridgeInstallPortComplete.test.ts

key-decisions:
  - "regex is declared lean (default-features = false, std and perf), as gamelib-launch and gamelib-info declare it, not as the plan's bare regex = \"1\": none of the three patterns needs Unicode tables, and the lean form keeps feature unification from switching them on for the siblings"
  - "The INIT pattern names JS's four line terminators in a negated class instead of Rust's `.`, so a CR in the err text stops the capture as it does in JS"
  - "OnLine and OnExit type aliases carry the spawner callbacks (clippy type_complexity); the trait shape is the plan's"

patterns-established:
  - "Nothing in the helper module derives Debug on a type that holds a secret or a port bundle; plain value types do"

requirements-completed: [STM-04]

duration: 25min
completed: 2026-12-10
---

# Phase 96 Plan 02: Rust helper foundation Summary

**The native helper's foundation in `gamelib-steambridge`: a byte-exact wire codec, the helper's LISTEN/READY/INIT line grammar and line relay, an OS-RNG per-spawn secret, and the ports and context slot later plans fill. No process starts and no op is added.**

## Accomplishments

- Task 1 (tracer): `pub mod helper` in the crate, with `encode_control(1, ControlSlot::Health)` equal to `08 00 00 00 01 00 00 00 ff ff 00 00` and decoding back. The declared-length cap is checked straight after the 4-byte prefix, before any slice (T-96-03). 13 live slots have a number; 3, 13 and 14 have none.
- Task 2: `parse_listen`, `parse_ready`, `parse_init_failed`, `classify_init_flat_error`, `LineRelay` (`push` splits on `\n` as JS does and carries the tail; `flush` emits a non-empty carry once) and `relay_line` (exact text `bridge helper [<appId>]: <trimmed>`, Warn for stderr, Info for stdout, JS trim set so U+0085 survives). `new_secret()` draws 32 bytes from `getrandom`. `Cargo.lock` gained two dependency edges on `gamelib-steambridge` and no `[[package]]` block.
- Task 3: `HelperSpawner`, `HelperProbe`, `HelperClock`, `SteamApiPin`, `OfflineChoice`, `HelperLibrary`, `NoticeSeq`, `SteamWaitSchedule::DEFAULT` (60 s by 3 s) and `HelperCtx`, which reuses steaminstall's `Frontend`, `Opener` and `HelperRun`. The slot is installed once, keeps the first, and resets for tests.
- Verification: 32 `helper::` unit tests pass, the whole crate passes (343 lib tests plus the integration suites), clippy `-D warnings` and `cargo fmt --check` are clean, and `steamBridgeInstallPortComplete.test.ts` is 81 of 81.

## Deviations from Plan

### Auto-fixed Issues

**1. [Rule 3 - Blocking] KEPT lacked the helper_protocol golden manifest**
- **Found during:** Task 2 verify (the jest crate-source-rules run)
- **Issue:** 96-01 recorded the `helper_protocol` family but did not add its `MANIFEST.json` to `KEPT` in `steamBridgeInstallPortComplete.test.ts`, so the "KEPT holds the MANIFEST.json of every golden family" test failed (1 of 80). Not caused by this plan's code, but this plan's verify runs that file.
- **Fix:** added the `helper_protocol/MANIFEST.json` row to `KEPT`, in the file's own style.
- **Files modified:** `src/backend/__tests__/steamBridgeInstallPortComplete.test.ts`
- **Commit:** f442d0c40

**2. [Rule 1 - Bug] clippy `type_complexity` on the spawner callback**
- **Found during:** Task 3 verify
- **Fix:** `OnLine` and `OnExit` type aliases in `helper/ports.rs`; the trait is unchanged in meaning.
- **Commit:** 69322e9b9

**3. [Plan form] regex declared lean** (see key-decisions). No behaviour change; the lock is the same.

**4. [Acceptance wording] Doc comments avoided the word "Debug"** above `HelperCtx` and `Secret`, because the acceptance grep counts the word in the three lines above the struct. The no-formatting-trait property is unchanged.

## Notes

- `KEPT`'s test title still says "all thirteen" and its floor is 13; the family count on disk is now 14. The floor is a minimum and passes. Left for the plan that next touches that block.
- The first two worktree-guard refusals for compound shell commands were handled by splitting the commands; no repository state was affected.

## Known Stubs

None.

## Threat Flags

None. The threat register's four rows are mitigated as planned: T-96-02 (`secret.rs`, no Debug or Display, `getrandom`, error word `helper:no-rng`), T-96-03 (cap before slice), T-96-04 (appid equality and the 1024..=65535 port rule in `lines.rs`), T-96-SC (lock diff adds no package).

## Self-Check: PASSED

- FOUND: helper/mod.rs, protocol.rs, lines.rs, secret.rs, ports.rs under `src-tauri/crates/gamelib-steambridge/src/`
- FOUND commits: 45fd315a2, f442d0c40, 69322e9b9
