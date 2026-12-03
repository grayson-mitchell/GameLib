---
status: testing
phase: 91-epic-legendary-runner
source: [91-VERIFICATION.md]
started: 2026-12-03T04:10:00Z
updated: 2026-12-03T03:54:07Z
---

## Current Test

number: 3
name: Push the branch and confirm the three-OS rust-test.yml CI legs are green
expected: |
  macOS, Linux and Windows all green, including the Windows path-rewrite and robocopy replays
awaiting: user response

## Tests

### 1. Run the live macOS gate 91-HUMAN-UAT.md items 1-6 on the signed 91.1 build (upgrade survival, install/launch/uninstall through the queue, update/repair/move/import, sign-out/in + EOS overlay lifecycle, network-down capture, capture-title confirmation)
expected: Every item reads pass; no Keychain prompt; installed state and per-game settings survive; EOS overlay installs, update-checks and removes live on macOS
result: blocked
blocked_by: prior-phase
reason: 91-HUMAN-UAT.md is run by the last plan of Phase 91.1 on the signed 91.1 build (D-21 split); that build does not exist yet and nothing in the gate file has run

### 2. Run `pnpm exec jest src/backend/__tests__/legendaryFixtureRedaction.test.ts` on the capture machine with the display-name / email / account-id literals supplied in the environment
expected: The literal-scan arm runs (files > 0) and finds nothing
result: pass

### 3. Push the branch and confirm the three-OS CI legs of rust-test.yml (gamelib-legendary and gamelib-legendary-cli are in the cargo test line) are green
expected: macOS, Linux and Windows all green, including the Windows path-rewrite and robocopy replays
result: [pending]

### 4. Confirm or overturn the overnight decisions D-21..D-32 (notably the 91 / 91.1 split that moves SC1-sign-in, SC2-launch and SC4 out of this phase)
expected: Operator accepts the split, or re-scopes
result: [pending]

### 5. Windows host check of the Rust install/update/move/EOS paths (robocopy move, Windows registry per-game overlay toggle, Windows Game Job kill) against real legendary
expected: Matches the goldens
result: [pending]

## Summary

total: 5
passed: 1
issues: 0
pending: 3
skipped: 0
blocked: 1

## Gaps
