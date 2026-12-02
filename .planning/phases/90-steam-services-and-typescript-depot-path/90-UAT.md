---
status: testing
phase: 90-steam-services-and-typescript-depot-path
source: [90-VERIFICATION.md]
started: 2026-12-03T00:00:00Z
updated: 2026-12-03T00:00:00Z
---

## Current Test

number: 1
name: No new Keychain prompt on a signed build (SC2 clause)
expected: |
  A signed 90.x build over a signed Phase 88 build, signed in: boot, Refresh, sign-out and sign-in raise no Keychain approval prompt beyond what the TS sidecar raised (same service, same account steam-refresh-token)
awaiting: user response

## Tests

### 1. No new Keychain prompt on a signed build (SC2 clause)
expected: A signed 90.x build over a signed Phase 88 build, signed in: boot, Refresh, sign-out and sign-in raise no Keychain approval prompt beyond what the TS sidecar raised (same service, same account steam-refresh-token)
result: [pending] carried to Phase 90.2's gate (D-03); the ROADMAP places the live proof there

### 2. First live Refresh, sign-in (QR, credentials, SteamGuard), sign-out, redeem error paths and guided client install through the shims
expected: Each behaves as the TypeScript did; the goldens are the oracle
result: [pending] carried to Phase 90.2's gate (D-03)

## Summary

total: 2
passed: 0
issues: 0
pending: 2
skipped: 0
blocked: 0

## Gaps
