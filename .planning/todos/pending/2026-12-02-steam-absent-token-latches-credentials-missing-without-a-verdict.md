---
created: 2026-12-02T05:10:00.000Z
title: "Steam session: an absent token writes credentialsMissing straight to the config, with no verdict, so the sign-in row is not told"
area: steam
files:
  - src-tauri/crates/gamelib-steamsvc/src/session.rs (SessionPolicy::acquire_inner, the token-absent branch)
  - src/backend/storeManagers/steam/rustSession.ts (acquireSession: the TS original)
severity: medium
platform: any
ready: code
---

## Problem

When `isLoggedIn` is true but the Keychain slot is empty, `SessionPolicy::acquire` refuses `token-absent` and sets
`credentialsMissing: true` directly through `ConfigPort`. It sends no `SignInChange::Verdict(Expired)`, so the sign-in
probe owner never records or publishes it, and the renderer's sign-in row is not told until something else
publishes. The credential-refusal path (`session--logon-rejected-credential`) goes through the verdict and does
publish.

Recorded by the 90-04 oracle (`session--token-absent-sets-credentials-missing`: the config holds the flag, the
outcomes list is empty) and copied as recorded by 90-08 (D-18): the port must not change behaviour inside a golden
diff.

## If it ever matters

Send `Verdict(Expired)` under the epoch fence instead of writing the key, and let the owner latch it (the owner
already latches `expired` into `credentialsMissing`). The golden's config comparison would then need the replay's
owner stand-in to do the write, which it already does for the rejected-logon cases.
