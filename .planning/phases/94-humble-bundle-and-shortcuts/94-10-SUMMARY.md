---
phase: 94-humble-bundle-and-shortcuts
plan: 10
subsystem: testing
tags: [humble, har, redaction, fixtures, wire-headers, cloudflare, next-server-actions]

requires:
  - phase: 94-humble-bundle-and-shortcuts
    provides: "94-06 wire recorder and redaction scan; 94-08 synthetic request goldens"
provides:
  - "recorded/real/: one redacted, pseudonymised real capture of the operator's Humble library in two parts (sync/ GETs, har/ filterUserLibrary POSTs and one order page)"
  - "WIRE_HEADERS.json: GETs as an HTTP client sends them, POSTs as the webview sends them (library-action is the 200 webview entry)"
  - "NOTES.md: the real-versus-synthetic differences as inputs for the 94-23 adapter port"
  - "harImport.ts HAR converter, the HAR mode of realCapture.oracle.test.ts, and the scan rules real Humble data needs (keyFormatted, real-shaped id, account uuid)"
affects: [94-23, 94-26, 94-29, 94-32]

actuals:
  tokens: 39000
  tasks: 4
  commits: 11
plan_head_before: 108771396a6e9c9614f9ee36caf123d2068a7714
plan_head_after: 9f528ae9bb32031b27432fb6b7f870e36bdfb12b

tech-stack:
  added: []
  patterns:
    - "HAR to redacted fixtures converter that refuses a path inside the repository and builds each exchange from named fields only"
    - "Structural pseudonymisation (fake-gamekey / fake-key / fake-user / fake-entitlement) consistent across answers and the next request's part 0"
    - "Redaction scan rule per identifier class, proven RED on planted values and on the real capture before the data was fixed"

key-files:
  created:
    - src/backend/testUtils/humbleOracle/harImport.ts
    - src/backend/testUtils/humbleOracle/__tests__/harImport.test.ts
    - src-tauri/crates/gamelib-humble/tests/fixtures/recorded/real/ (CAPTURE.json, WIRE_HEADERS.json, NOTES.md, har/, sync/)
  modified:
    - src/backend/humble/__tests__/oracle/realCapture.oracle.test.ts
    - src/backend/__tests__/humbleFixtureRedaction.test.ts
    - src/backend/testUtils/humbleOracle/wireRecorder.ts

key-decisions:
  - "WIRE_HEADERS.json needed no re-derivation: library-action is a 200 webview entry whose caller headers are accept, next-action, next-router-state-tree and whose multipart fields end with 0"
  - "userId and productEntitlementId are pseudonymised by the converter and scanned for; the committed har/ was rewritten offline with the same mapping because the HAR was already deleted"
  - "The redeem POST stays uncaptured (D-05); the not_authenticated reply shape is taken from debug Evidence 06:42, not from the capture"

patterns-established:
  - "A real capture is committed only after a scan rule exists for every identifier class it carries; a new class found at review time gets its rule first (RED on the real files), then the data fix"

requirements-completed: [SVC-04]

coverage:
  - id: D1
    description: "A redacted real capture exists in two parts and replays offline"
    requirement: SVC-04
    verification:
      - kind: unit
        ref: "pnpm exec jest src/backend/humble/__tests__/oracle/realCapture.oracle.test.ts (replay branch, not skipped)"
        status: pass
    human_judgment: false
  - id: D2
    description: "The capture and NOTES.md identify nothing (account uuid, key values, gamekeys, cookies)"
    requirement: SVC-04
    verification:
      - kind: unit
        ref: "pnpm exec jest src/backend/__tests__/humbleFixtureRedaction.test.ts (24 tests, scan over recorded/real without the literal env)"
        status: pass
    human_judgment: false
  - id: D3
    description: "WIRE_HEADERS.json pins GETs as HTTP and POSTs as webview, and NOTES.md lists the differences for 94-23"
    requirement: SVC-04
    verification:
      - kind: other
        ref: "the node allowlist check in the Task 4 verify command, plus test -s NOTES.md"
        status: pass
    human_judgment: false

duration: multi-session (operator HAR step in between)
completed: 2026-12-06
status: complete
---

# Phase 94 Plan 10: Real Humble capture Summary

**One real, redacted capture of the operator's Humble library (4 `filterUserLibrary` POST pages, one order page, the GET set and chunk scan), a HAR converter and scan rules for it, and a NOTES.md that lists each difference from the synthetic builders for the 94-23 adapter port.**

## Accomplishments

- Tasks 1 and 2 (earlier sessions): the operator-armed capture runner, the HAR converter, HAR mode, `sync/` normalisation and the scan rules (`keyFormatted`, real-shaped `id`, the real order-page address).
- Task 3: the operator exported a HAR, converted it in their own terminal (4 POST pages, 1 order page, 0 chunks, 50 dropped entries of which 20 pseudo-headers), the scan passed with the account and email literals set, and the HAR was deleted.
- Task 4: checked `WIRE_HEADERS.json` against the fourth truth (no change needed), compared the capture with the synthetic builders and the TS POST, wrote `NOTES.md`, and re-ran the scan and the replay branch.

## Key findings for 94-23 (full list in `recorded/real/NOTES.md`)

- Row 0 is `{a, q, i, b}`, not `{a, f, b}`; `q` echoes the URL query. Row 1 keys are `results, bundlesCount, pagination, success, requestId`, with no `error`/`retryable` on a success.
- A revealed key's value sits in `redemptionData.keyFormatted` with `redeemedAt` set; `gameKey` stays `null`. `directRedeem` is `null`, not a boolean.
- No `$D` date anywhere: dates are plain ISO strings and `redemptionExpiryDate` is the `$undefined` marker. Items also carry `subTitle`, `type`, `userId`, `contentId`, `productEntitlementId`, `collection`, `deliveryMethods`, three item-level `$undefined` markers; download-only items have `keys: []` and one `downloads` entry.
- The browser POST sends no `next-url`; the router-state-tree is byte-equal to the TS constant; the multipart order, `cursor = 5 * page`, `requestId` counting 1..4 and part 0 equal to the previous response with `$undefined` keys dropped all match `postLibraryAction` and `mirrorPrevState`. The webview port should pass only `accept`, `next-action`, `next-router-state-tree`.
- The action id in the HAR POSTs differs from the one `discoverActionId` finds in sync/ (redeploy between captures, not a defect). The discovery regex matches the real chunk text (minified `a0.callServer` form) and finds the id in the last scanned chunk. `redeemEntitlementAction` is not in any library chunk.
- Document bodies are stored as script-path lists, not HTML. The real order page address carries a `content` segment and an id; whether that id is a result row's gamekey is unverified (open for 94-26 / 94-32).

## Task Commits

1. Task 1: `d461c65de`, `cf2e7b5cf`
2. Task 2: `b17e20992`, `24b659258`, `cf4ff2928`, `ddb63dfb7`, `c2ab6fcc8`, `eb7299eea`
3. Task 3: operator-run, no commit
4. Task 4: `7ae99734c` (converter and scan fix), `efc02ac6e` (the capture and NOTES.md), `9f528ae9b` (NOTES.md open item)

`commits: 11` counts the commits this plan authored, found by subject and by path. A raw `git rev-list` count from `plan_head_before` is far larger because other work landed on main in between.

## Deviations from Plan

### Auto-fixed Issues

**1. [Rule 2 - Missing critical functionality] The converter left `userId` and `productEntitlementId` as real uuids**
- **Found during:** Task 4, reviewing the flight row shapes for NOTES.md.
- **Issue:** every result item carries the account's own uuid (`userId`, one value across all items) and a per-entitlement uuid; T-94-67 named only `id` fields, so both were committed-to-be in `har/` bodies and in part `0` of the POSTs. The operator's review did not flag them.
- **Fix:** RED tests first (a planted-uuid case in `harImport.test.ts`, an `account uuid field` rule in `humbleFixtureRedaction.test.ts`, which also failed on the real `har/` files); the converter now maps them to `fake-user-NNNN` and `fake-entitlement-NNNN`; the committed `har/` was rewritten offline with the same mapping (the HAR was already deleted, so the converter could not be re-run). No uuid remains in `har/`, `sync/` JSON, `CAPTURE.json` or `WIRE_HEADERS.json`; public build chunks keep their own uuids.
- **Files modified:** `src/backend/testUtils/humbleOracle/harImport.ts`, its test, `src/backend/__tests__/humbleFixtureRedaction.test.ts`, `recorded/real/har/*`.
- **Commits:** `7ae99734c`, `efc02ac6e`.

**2. [Rule 3 - Blocking] NOTES.md tripped the scan on address-shaped text**
- **Issue:** a library path followed by a gamekey placeholder or a trailing backtick matched the `gamekey in a path` and `Linux home path` rules. NOTES.md was reworded to describe the addresses in words. No rule was loosened.

None other. WIRE_HEADERS.json and `deriveWebviewWireHeaders` needed no fix.

## Known Stubs

None.

## Threat Flags

None. The new `account uuid` identifier class is covered by T-94-67's mitigation, now with a scan rule.

## Notes for the orchestrator

- STATE.md was deliberately not touched: it carries unrelated uncommitted edits and its live position is phase 90.3, so `state.advance-plan` would have moved the wrong pointer. ROADMAP.md progress (23/32, the 94-10 box) was updated and committed. REQUIREMENTS.md does not exist, so `requirements.mark-complete SVC-04` was a no-op.
- The operator confirmed har/ identified nothing before the `userId` fix; the committed state now holds no real uuid. A fresh look at `recorded/real/har/` is cheap if they want one.

## Self-Check: PASSED

All created files exist (`recorded/real/` CAPTURE.json, WIRE_HEADERS.json, NOTES.md, har/, sync/; harImport.ts and its test). Commits `7ae99734c`, `efc02ac6e`, `9f528ae9b` and the Task 1 and 2 commits are ancestors of HEAD. The Task 4 verify command passes.
