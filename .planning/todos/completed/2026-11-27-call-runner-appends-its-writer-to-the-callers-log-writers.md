---
created: 2026-11-27T09:30:00.000Z
title: "callRunner appends its writer to the caller's options.logWriters, so a reused options object writes each chunk several times"
area: launch
files:
  - src/backend/runnerAdapter.ts:181-182 (options.logWriters ??= []; options.logWriters.push(...))
severity: minor
platform: any
ready: code
---

## Problem

88.2 code review IN-01, deferred in 88.2 UAT test 2 (matches the old TS). Every call pushes the runner's writer onto
the caller's own array. A caller that reuses one options object (a retry loop) ends up with the writer several times;
the new per-writer `handOff()` then sends one target per copy and every chunk is written once per copy.

## Solution

Copy the array (`const writers = [...(options.logWriters ?? []), runnerWriter]`) instead of mutating the caller's.
Check no caller relies on reading the appended writer back.

## Resolution (quick 261129-ads, 2026-11-29)

**Cause.** The 88.2-16 adapter kept the deleted TS runner's append onto the caller's array as parity (88.2 code review
IN-01, deferred at 88.2 UAT test 2). With one `handOff()` target per writer, a reused options object sent the runner's
target once per copy, so every chunk was written once per copy.

**Change.** `callRunner` in `src/backend/runnerAdapter.ts` builds a local copy (the caller's writers, then the runner's)
and hands off from it. The caller's array, or its absence, is left as it was. The hand-off order, the once-per-call claim
and the claim-after-flush ordering are unchanged. The header doc no longer calls the append parity.

**Callers.** No file under `src/` or `meta/` other than the adapter reads `.logWriters`, and every call site passes a
fresh object literal (the legendary `MemoryError` retry included), so no caller relied on the appended writer and none
changes. The only reader was the adapter's own test, which is inverted.

**Rust side.** `launch_runner_call` takes `log_targets` by value, and no golden records the caller's array after a
`callRunner` call, so no Rust code, golden or `deltas.json` changes.

**Verified.** On the Windows host: RED was 3 failed of 35 (the hand-off test now asserting the caller's array is
untouched, and the two reused-options tests); after the fix `runnerAdapter.test.ts` reports 35 passed, 0 failed. Fix
commit `38103e829`.
