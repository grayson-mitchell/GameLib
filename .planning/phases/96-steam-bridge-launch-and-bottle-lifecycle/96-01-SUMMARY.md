---
phase: 96-steam-bridge-launch-and-bottle-lifecycle
plan: 01
subsystem: testing
tags: [golden, oracle, steam-bridge, helper-protocol, wire-codec, jest, rust-gate]
status: complete

requires:
  - phase: 95-steam-bridge-install
    provides: the steamBridgeOracle harness (goldenCase, writeOrCompareGolden, syncManifest, assertManifest) and the gamelib-steambridge golden gate (gate_tags.rs)
provides:
  - the helper_protocol golden family (19 cases) recorded from the real bridge/protocol.ts
  - GATE_TAGS with the eight 96-family live-gate tags (D-08)
  - gate_tags.rs FAMILIES at 14 naming helper_protocol
affects: [96-04 helper/protocol.rs replay, every later 96 recording that tags a case with a 96.4 live-gate item, 96-26 tag floors]

actuals:
  tokens: 14000
  tasks: 2
  commits: 2
plan_head_before: fd168a54432e7f3a1e8ea50da87f0a2c6de07401
plan_head_after: 44f4574898c6abc52c60968da22ba9152f170f82
commits: 2

tech-stack:
  added: []
  patterns:
    - "Call-table oracle: a case is a list of {op, input, run} calls; buffers are lowercase hex, a throw is recorded as {threw, message}"
    - "Blobs too large for hex (frame at MAX_FRAME_BYTES) are recorded as a structured spec (declaredLength, ids, blob length, bodyFill) plus length and all-fill result"

key-files:
  created:
    - src/backend/__tests__/oracle/steamBridgeHelperProtocol.oracle.test.ts
    - src-tauri/crates/gamelib-steambridge/tests/fixtures/golden/helper_protocol/MANIFEST.json
    - src-tauri/crates/gamelib-steambridge/tests/fixtures/golden/helper_protocol/ (19 helper_protocol--*.json cases)
  modified:
    - src/backend/testUtils/steamBridgeOracle/harness.ts
    - src-tauri/crates/gamelib-steambridge/tests/gate_tags.rs

key-decisions:
  - "Every helper_protocol case is tagged none: the eight new 96 tags exist for later recordings (floors land in 96-26), none of the wire-codec vectors localises a live-gate item"
  - "The two 64 KiB frames (declared length exactly MAX_FRAME_BYTES, request and response) are recorded as a structured spec and a length plus all-fill result, not as 131 KB hex strings"
  - "Two concatenated frames record only the first decoded frame: protocol.ts decode exposes no consumed-byte count"

patterns-established:
  - "Record before port: the Rust helper codec in 96-04 replays this family"

requirements-completed: [STM-04]

duration: 20min
completed: 2026-12-10
---

# Phase 96 Plan 01: helper_protocol golden family Summary

**The native helper's whole wire codec (every frame kind, constant and decode error of bridge/protocol.ts) recorded as a 19-case `helper_protocol` golden family, plus the eight 96 live-gate tags in the oracle vocabulary.**

## Accomplishments

- Task 1 (tracer): one vector, `helper_protocol--control-health-frame`, recorded from the real `protocol.ts`, compared on the default run, and loaded by the Rust gate. A hand edit of one hex digit in the golden fails the compare (checked, then restored). `GATE_TAGS` gained `helper-steam-wait`, `two-games-at-once`, `launch-verified-relaunch`, `stop-mid-session`, `deadline-fired`, `bottle-reuse`, `bottle-remove-sibling-untouched`, `builtin-engine-selection` before `none`; `FAMILIES` went 13 to 14.
- Task 2: the remaining 18 cases: constants (including the retired slots 3, 13, 14 as data), `encodeControl` for every slot, request and response round trips (every ordinal, empty and 3-byte arg blobs, request id 0 and 0xffffffff, SteamID blob, empty ret blob, the three WHOAMI error reasons), `encodeHello` with and without `HELLO_ROLE_PROBE` and the two malformed secrets, the range guards (-1, 2^32, ordinal 65536, slot 65536, status 256), the encode frame cap, and every decode error.
- Edges recorded as the plan required: a declared length of exactly `MAX_FRAME_BYTES` decodes (request and response); `MAX_FRAME_BYTES + 1` with only the length field supplied throws `FrameTooLargeError` before any body is read (a `FrameTruncatedError` there would mean the cap was checked late); zero-length arg and ret blobs round-trip; buffers of 0 and 3 bytes throw `FrameTruncatedError`.
- MANIFEST `{count: 19, floor: 19}`; `HELPER_PROTOCOL_FLOOR = 19` in the test; the floor guard fails on an empty case list.

## Verification

- `jest` on the oracle test (write run, then compare run): 22 passed.
- `jest` on the oracle test with the harness test: passed (Task 1).
- `cargo test -p gamelib-steambridge --test gate_tags --test golden_loader`: 12 + 18 passed; `cargo fmt -p gamelib-steambridge --check` clean.
- `pnpm codecheck` clean; `npx prettier --check` clean on `harness.ts` and the oracle test (golden JSON is prettier-ignored, `gate_tags.rs` is checked by `cargo fmt`).
- No home path or user name appears in any golden (grep for `/Users/` and the user name found nothing).

## Deviations from Plan

None. The plan executed as written. One implementation note: the plan's "profile-free if possible" branch did not apply, because `recordStep` and `goldenCase` take a profile, so the oracle runs inside `withSteamBridgeOracleProfile` as the verdict oracle does (the case still touches no file, process or socket).

## Known Stubs

None.

## Threat Flags

None. T-96-01 mitigated: vectors are synthetic (`'a'` x 64 secret, fixed ids), nothing of the operator's machine is touched.

## Self-Check: PASSED

- FOUND: src/backend/__tests__/oracle/steamBridgeHelperProtocol.oracle.test.ts
- FOUND: src-tauri/crates/gamelib-steambridge/tests/fixtures/golden/helper_protocol/MANIFEST.json (19 case files)
- FOUND commits: d184455a6 (Task 1), 44f457489 (Task 2)
