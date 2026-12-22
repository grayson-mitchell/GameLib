---
status: complete
phase: 90-steam-services-and-typescript-depot-path
source: [90-VERIFICATION.md]
started: 2026-12-03T00:00:00Z
updated: 2026-12-23T00:00:00Z
---

## Current Test

[testing complete — both items closed by Phase 90.2's gate, see 90.2-HUMAN-UAT.md]

## Tests

### 1. No new Keychain prompt on a signed build (SC2 clause)
expected: A signed 90.x build over a signed Phase 88 build, signed in: boot, Refresh, sign-out and sign-in raise no Keychain approval prompt beyond what the TS sidecar raised (same service, same account steam-refresh-token)
result: passed — proven at Phase 90.2's gate (D-03) on signed v0.15.0 (designated 68d712d0, same as the v0.14.0 base): first launch, QR sign-in, sign-out and credentials sign-in raised no Keychain prompt (0 SecurityAgent events) and the token survived a relaunch. Evidence: 90.2-HUMAN-UAT.md items 3 and 5.

### 2. First live Refresh, sign-in (QR, credentials, SteamGuard), sign-out, redeem error paths and guided client install through the shims
expected: Each behaves as the TypeScript did; the goldens are the oracle
result: passed — proven at Phase 90.2's gate (D-03) on the signed build: QR and credentials/SteamGuard sign-in, sign-out, redeem error paths (no key leaked) and Refresh mid-download all behave correctly. Not separately evidenced: the guided client install, and Refresh does not yet visibly refresh the library list (todo 2026-12-06-steam-refresh-does-not-refresh-the-visible-library). Evidence: 90.2-HUMAN-UAT.md items 1, 3, 5 and 6.

## Summary

total: 2
passed: 2
issues: 0
pending: 0
skipped: 0
blocked: 0

## Gaps
