---
created: 2026-12-02T06:40:00.000Z
title: "Steam redeem: the handler's own invalid-request check repeats the schema's and is reachable only by a direct call"
area: steam
files:
  - src-tauri/crates/gamelib-steamsvc/src/redeem.rs (RedeemPayload::validate, RedeemPayload::from_untrusted)
  - src/backend/sidecar/steamAuthFlowRegistration.ts (the redeemSteamKey handler)
severity: minor
platform: any
ready: code
---

## Problem

Two checks guard the same payload. The inbound schema (`redeemSteamKey` in `src/common/types/ipc/steamAuth.ts`, a strict
object of `store: 'steam'` and a 1-64 character `key`) refuses a malformed store, an empty key, a non-string key, a null
payload, an extra property and an over-long key with `IPC_INVALID_ARGS` before the handler runs. The handler then checks
`store`, `key` type and `key` emptiness again and answers `{ outcome: 'error', message: 'invalid-request' }`, but that
branch can only be reached by calling the handler directly.

Recorded by the 90-04 oracle (`redeem--malformed-store`, `redeem--empty-key`, `redeem--non-string-key`,
`redeem--null-payload`) and copied as recorded by 90-12 (D-18): the Rust keeps both, `RedeemPayload::validate` (the
schema) and `RedeemPayload::from_untrusted` (the handler's check, `redeem_untrusted`).

## If it ever matters

90-15's native channel parses its Args struct once (`deny_unknown_fields`, the schema's bounds) and can drop
`from_untrusted` and `redeem_untrusted`, answering `IPC_INVALID_ARGS` on the wire. Until then the second check is dead
weight, not a defect.

## Resolution (2026-12-03)

Fixed in quick 261203-nwy (refactor commit `09ccb31b1`). `RedeemPayload::from_untrusted` and `redeem_untrusted` are
deleted; `RedeemPayload::validate` is the one payload check in `gamelib-steamsvc`.

Where this todo was not exact: the native channel had already been parsing with `validate` alone since 90-15
(`decode_redeem` in `src-tauri/src/steamsvc_dispatch.rs` answers `IPC_INVALID_ARGS` with the failing paths and codes), so
only the crate's dead second check, reachable from the replay alone, was left. The TS handler named here went in 90-15.

The four recordings (`redeem--empty-key`, `redeem--malformed-store`, `redeem--non-string-key`, `redeem--null-payload`)
are kept as recorded, and `MANIFEST.json` did not change. Their `redeemSteamKey.handlerOnly` step now replays as a
documented delta (`tests/fixtures/golden/redeem/deltas.json`): `validate` must refuse the input with exactly the refusal
the same case's own `validateInbound` step recorded. A guard test pins the delta table to the four cases that hold a
handler-only step.

Evidence (run on Windows, `-j 2`). Before `deltas.json` existed, the guard test failed with "redeem/deltas.json exists:
Os { code: 2, kind: NotFound, ... }". After: the whole crate is 171 passed, 0 failed (170 before this task, which already
held the two tests of the refusal-cause fix), with all 23 `redeem` recordings replayed; the shell's `steamsvc_dispatch`
tests are 49 passed (49 before), including the signed-out `not-connected` answer; the retired oracle
`steamSvcRedeem.oracle.test.ts` is 3 passed; pinned clippy (1.99.1) shows no warning in `gamelib-steamsvc`; and no
`from_untrusted` or `redeem_untrusted` is left under `src-tauri`.
