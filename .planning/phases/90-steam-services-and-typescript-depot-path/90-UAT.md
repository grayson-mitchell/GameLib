---
status: partial
phase: 90-steam-services-and-typescript-depot-path
source: [90-VERIFICATION.md]
started: 2026-12-03T00:00:00Z
updated: 2026-12-03T12:00:00Z
---

## Current Test

[testing paused — 2 items outstanding]

## Tests

### 1. No new Keychain prompt on a signed build (SC2 clause)
expected: A signed 90.x build over a signed Phase 88 build, signed in: boot, Refresh, sign-out and sign-in raise no Keychain approval prompt beyond what the TS sidecar raised (same service, same account steam-refresh-token)
result: blocked
blocked_by: release-build
reason: needs a signed 90.x build; live proof carried to Phase 90.2's gate (D-03), user chose to defer 2026-12-03

### 2. First live Refresh, sign-in (QR, credentials, SteamGuard), sign-out, redeem error paths and guided client install through the shims
expected: Each behaves as the TypeScript did; the goldens are the oracle
result: blocked
blocked_by: release-build
reason: live Steam sign-in/redeem/installer run; carried to Phase 90.2's gate (D-03), user chose to defer 2026-12-03

## Summary

total: 2
passed: 0
issues: 0
pending: 0
skipped: 0
blocked: 2

## Gaps
