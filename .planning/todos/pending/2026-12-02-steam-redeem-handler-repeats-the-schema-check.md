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
