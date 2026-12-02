---
created: 2026-12-02T05:00:00.000Z
title: "Steam token store: a failed Keychain delete or write is silent to its caller, so a signed-out session can come back"
area: steam
files:
  - src-tauri/crates/gamelib-steamsvc/src/token.rs (CachedToken::clear, CachedToken::write)
  - src/backend/sidecar/keyringTokenStore.ts (clearToken, setToken: the TS original)
severity: medium
platform: any
ready: code
---

## Problem

`CachedToken::clear()` and `CachedToken::write()` return nothing, as the TS `clearToken()` / `setToken()` did.
When the Keychain delete rejects, the cache is left invalidated and one warning is logged, but the caller (the
sign-out path) cannot tell: sign-out looks successful, and the next read returns the token that is still stored.
A signed-out session can come back. A failed write is silent the same way.

Recorded by the 90-01 oracle (`token--failed-clear-leaves-invalidated`, `token--failed-write-leaves-invalidated`)
and copied as recorded by 90-07 (D-18): the port must not change behaviour inside a golden diff.

## Why it is parked

It is the documented totality design (every method resolves; a failure is a fixed-text warning), and the goldens
pin the cache state after a failure, not the return value, so the fix does not change a recorded step.

## If it ever matters

Return the source's `Result<(), TokenFailure>` from `clear` and `write`, and have sign-out surface a
"could not remove the stored sign-in" notice instead of reporting success. The golden replays and the call-count
tests in `tests/token_source.rs` would need no edit beyond ignoring the new return value.
