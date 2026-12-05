---
created: 2026-11-27T13:00:00.000Z
title: "callRunner's logSanitizer takes any function in the TS; the Rust runner takes the two named sanitizers only"
area: launch
files:
  - src/common/types.ts:549 (logSanitizer?: (line: string) => string)
  - src/backend/commandRunner.ts:505 (onChunk applies the function to the writers' text)
  - src/backend/__tests__/oracle/runner.oracle.test.ts (the mask-secret test-local sanitizer and the test-local-sanitizer delta)
  - src-tauri/crates/gamelib-launch/src/runner/sanitize.rs (LogSanitizer { GogAuth, NileAuth })
  - src-tauri/crates/gamelib-launch/tests/golden_runner.rs (the case replayed with the writers' raw text blanked)
severity: minor
platform: any
ready: code
---

## Problem

Recorded by 88.2-08 (D-20: kept as recorded, not fixed in the port). The TS `RunnerOptions.logSanitizer` is any
`(line: string) => string`. Only two exist in the product (gog's and nile's `authLogSanitizer`), and the Rust
`call_runner` takes them by name (`logSanitizer: "gogAuth" | "nileAuth"`). The one golden case that hands the TS a
function of the test's own (`mask-secret`, `line.replace('SECRET', '***')`) cannot be reproduced, so it replays with the
text written to the log writers blanked on both sides (`test-local-sanitizer` in golden/runner/deltas.json); the result,
the stream, the window, the write order and every other entry are still compared.

## Solution

Not part of the port. 88.2-22 moves the TS call sites to the sanitizer names; at that point the TS type can narrow to the
two names too, and the `mask-secret` case can be re-recorded with a named sanitizer so the writers' text is compared
byte for byte instead of blanked.

## Resolution (2026-12-04)

Closed in quick 261204-oux with no code change. Both halves of the Solution above were settled by later 88.2 plans.

The narrowing is done. 88.2-22 (`c59633983`) moved the call sites to names (`gog/user.ts` passes `'gogAuth'`,
`nile/user.ts` passes `'nileAuth'`). The narrowing came with it: `RunnerOptions.logSanitizer` in `src/common/types.ts`
is `'gogAuth' | 'nileAuth'`, and the rustInvoke schema is `z.enum(['gogAuth', 'nileAuth'])`. No arbitrary-function
sanitizer exists anywhere in the product.

The `mask-secret` re-record cannot happen and is not owed. 88.2-23 (`3ec0dd557`) retired the runner oracle drivers
(`runner.oracle.test.ts` no longer exists). 88.2-24 (`686537757`) deleted the TS command runner (`commandRunner.ts`).
Nothing is left that can record a golden, and a hand-written `gogAuth` expectation for that case would be fabricated
data, not a recording. So the case stays as recorded and replays under the `test-local-sanitizer` delta in
`golden/runner/deltas.json`, with only the writers' text blanked. The named sanitizers' output is still compared byte for
byte in `golden_redaction.rs`, and `sanitize.rs` still asserts that `"mask-secret"` does not parse as a `LogSanitizer`.
That delta is now permanent, not pending.
